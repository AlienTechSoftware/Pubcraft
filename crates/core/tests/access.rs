use std::collections::BTreeMap;

use pubcraft_core::access::{self, AccessFormat};
use pubcraft_core::merge::{self, MailMergeState, Recipients};

// ---------------------------------------------------------------------------------------------
// Clean-room synthetic Access (.mdb / .accdb) fixture builder
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy)]
enum ColKind {
    Bool,
    Int16,
    Int32,
    Currency,
    Double,
    DateTime,
    Text,
    Memo,
}

impl ColKind {
    const fn code(self) -> u8 {
        match self {
            Self::Bool => 0x01,
            Self::Int16 => 0x03,
            Self::Int32 => 0x04,
            Self::Currency => 0x05,
            Self::Double => 0x07,
            Self::DateTime => 0x08,
            Self::Text => 0x0A,
            Self::Memo => 0x0C,
        }
    }

    const fn is_fixed(self) -> bool {
        !matches!(self, Self::Text | Self::Memo)
    }

    const fn size(self) -> u16 {
        match self {
            Self::Bool => 0,
            Self::Int16 => 2,
            Self::Int32 => 4,
            Self::Currency | Self::Double | Self::DateTime => 8,
            Self::Text => 255,
            Self::Memo => 0,
        }
    }
}

#[derive(Clone)]
enum Cell<'a> {
    Null,
    Bool(bool),
    Int16(i16),
    Int32(i32),
    Currency(i64),
    Double(f64),
    DateTime(f64),
    Text(&'a str),
    CompressedText(&'a str),
    MemoInline(&'a str),
}

struct ColSpec<'a> {
    name: &'a str,
    kind: ColKind,
}

struct TableSpec<'a> {
    name: &'a str,
    obj_type: i16,
    flags: i32,
    cols: Vec<ColSpec<'a>>,
    rows: Vec<Vec<Cell<'a>>>,
    include_deleted_dummy: bool,
    with_usage_map: bool,
}

struct DbBuilder<'a> {
    jet3: bool,
    sig: &'a [u8; 16],
    ver: u32,
    tables: Vec<TableSpec<'a>>,
}

impl<'a> DbBuilder<'a> {
    fn jet3() -> Self {
        Self { jet3: true, sig: b"Standard Jet DB\0", ver: 0x00, tables: Vec::new() }
    }

    fn jet4() -> Self {
        Self { jet3: false, sig: b"Standard Jet DB\0", ver: 0x01, tables: Vec::new() }
    }

    fn ace(ver: u32) -> Self {
        Self { jet3: false, sig: b"Standard ACE DB\0", ver, tables: Vec::new() }
    }

    fn add_table(&mut self, spec: TableSpec<'a>) {
        self.tables.push(spec);
    }

    fn page_size(&self) -> usize {
        if self.jet3 { 2048 } else { 4096 }
    }

    fn build(&self) -> Vec<u8> {
        let ps = self.page_size();
        // Page 0: header, Page 1: unused bitmap placeholder, Page 2: MSysObjects TDEF, Page 3: MSysObjects Data
        let mut pages: Vec<Vec<u8>> = vec![vec![0u8; ps]; 4];

        // Header page
        pages[0][0..4].copy_from_slice(&[0x00, 0x01, 0x00, 0x00]);
        pages[0][4..20].copy_from_slice(self.sig);
        pages[0][20..24].copy_from_slice(&self.ver.to_le_bytes());

        // Allocate TDEF + Data pages for each table
        let mut catalog_rows: Vec<(i32, &str, i16, i32)> = vec![(2, "MSysObjects", 1, i32::MIN), (99, "MSysACEs", 1, 2)];

        for t in &self.tables {
            let tdef_page_num = pages.len() as u32;
            pages.push(vec![0u8; ps]);

            let data_page_num = if t.rows.is_empty() && !t.include_deleted_dummy {
                None
            } else {
                let p = pages.len() as u32;
                pages.push(vec![0u8; ps]);
                Some(p)
            };

            let used_pages_ptr = if t.with_usage_map {
                let map_page_num = pages.len() as u32;
                pages.push(vec![0u8; ps]);
                let mut map_rec = vec![0x00u8];
                map_rec.extend_from_slice(&0u32.to_le_bytes());
                let mut mask = vec![0u8; 8];
                if let Some(dp) = data_page_num {
                    let byte = (dp as usize) / 8;
                    let bit = (dp as usize) % 8;
                    if byte >= mask.len() {
                        mask.resize(byte + 1, 0);
                    }
                    mask[byte] |= 1 << bit;
                }
                map_rec.extend_from_slice(&mask);
                self.write_data_page(&mut pages[map_page_num as usize], tdef_page_num, &[map_rec]);
                map_page_num << 8
            } else {
                0
            };

            self.write_tdef(&mut pages[tdef_page_num as usize], &t.cols, t.rows.len() as u32, used_pages_ptr);

            if let Some(dp) = data_page_num {
                let mut raw_rows = Vec::new();
                if t.include_deleted_dummy {
                    raw_rows.push(self.encode_row(&t.cols, &t.rows[0]));
                }
                for r in &t.rows {
                    raw_rows.push(self.encode_row(&t.cols, r));
                }
                self.write_data_page(&mut pages[dp as usize], tdef_page_num, &raw_rows);
                if t.include_deleted_dummy {
                    let off_pos = if self.jet3 { 10 } else { 14 };
                    let raw_off = u16::from_le_bytes([pages[dp as usize][off_pos], pages[dp as usize][off_pos + 1]]);
                    pages[dp as usize][off_pos..off_pos + 2].copy_from_slice(&(raw_off | 0x8000).to_le_bytes());
                }
            }

            catalog_rows.push((tdef_page_num as i32, t.name, t.obj_type, t.flags));
        }

        // Write MSysObjects TDEF (page 2) and MSysObjects Data (page 3)
        let msys_cols = vec![
            ColSpec { name: "Id", kind: ColKind::Int32 },
            ColSpec { name: "Name", kind: ColKind::Text },
            ColSpec { name: "Type", kind: ColKind::Int16 },
            ColSpec { name: "Flags", kind: ColKind::Int32 },
        ];
        self.write_tdef(&mut pages[2], &msys_cols, catalog_rows.len() as u32, 0);
        let msys_rows: Vec<Vec<u8>> = catalog_rows
            .iter()
            .map(|(id, name, obj_type, flags)| {
                self.encode_row(&msys_cols, &[Cell::Int32(*id), Cell::Text(name), Cell::Int16(*obj_type), Cell::Int32(*flags)])
            })
            .collect();
        self.write_data_page(&mut pages[3], 2, &msys_rows);

        pages.into_iter().flatten().collect()
    }

    fn write_tdef(&self, page: &mut [u8], cols: &[ColSpec<'_>], num_rows: u32, used_pages_ptr: u32) {
        page[0] = 0x02;
        page[1] = 0x01;
        let num_var = cols.iter().filter(|c| !c.kind.is_fixed()).count() as u16;
        let num_cols = cols.len() as u16;

        let mut payload = Vec::new();
        if self.jet3 {
            payload.extend_from_slice(&0u32.to_le_bytes()); // tdef_len placeholder
            payload.extend_from_slice(&num_rows.to_le_bytes());
            payload.extend_from_slice(&1u32.to_le_bytes()); // autonum
            payload.push(0x4E); // 'N'
            payload.extend_from_slice(&num_cols.to_le_bytes());
            payload.extend_from_slice(&num_var.to_le_bytes());
            payload.extend_from_slice(&num_cols.to_le_bytes());
            payload.extend_from_slice(&0u32.to_le_bytes()); // num_idxs
            payload.extend_from_slice(&0u32.to_le_bytes()); // num_real_idxs
            payload.extend_from_slice(&used_pages_ptr.to_le_bytes());
            payload.extend_from_slice(&0u32.to_le_bytes()); // free_pages_ptr

            let mut fixed_off = 0u16;
            let mut var_off = 0u16;
            for (i, c) in cols.iter().enumerate() {
                let mut e = [0u8; 18];
                e[0] = c.kind.code();
                e[1..3].copy_from_slice(&(i as u16).to_le_bytes());
                if c.kind.is_fixed() {
                    e[13] = 0x01 | if c.kind.code() != 0x01 { 0x02 } else { 0 };
                    e[14..16].copy_from_slice(&fixed_off.to_le_bytes());
                    fixed_off += c.kind.size();
                } else {
                    e[3..5].copy_from_slice(&var_off.to_le_bytes());
                    e[13] = 0x02;
                    var_off += 1;
                }
                e[5..7].copy_from_slice(&(i as u16).to_le_bytes());
                e[16..18].copy_from_slice(&c.kind.size().to_le_bytes());
                payload.extend_from_slice(&e);
            }
            for c in cols {
                let b = c.name.as_bytes();
                payload.push(b.len() as u8);
                payload.extend_from_slice(b);
            }
        } else {
            payload.extend_from_slice(&0u32.to_le_bytes()); // tdef_len placeholder
            payload.extend_from_slice(&0u32.to_le_bytes());
            payload.extend_from_slice(&num_rows.to_le_bytes());
            payload.extend_from_slice(&1u32.to_le_bytes()); // autonum
            payload.extend_from_slice(&[0u8; 16]);
            payload.push(0x4E); // 'N'
            payload.extend_from_slice(&num_cols.to_le_bytes());
            payload.extend_from_slice(&num_var.to_le_bytes());
            payload.extend_from_slice(&num_cols.to_le_bytes());
            payload.extend_from_slice(&0u32.to_le_bytes()); // num_idxs
            payload.extend_from_slice(&0u32.to_le_bytes()); // num_real_idxs
            payload.extend_from_slice(&used_pages_ptr.to_le_bytes());
            payload.extend_from_slice(&0u32.to_le_bytes()); // free_pages_ptr

            let mut fixed_off = 0u16;
            let mut var_off = 0u16;
            for (i, c) in cols.iter().enumerate() {
                let mut e = [0u8; 25];
                e[0] = c.kind.code();
                e[5..7].copy_from_slice(&(i as u16).to_le_bytes());
                e[9..11].copy_from_slice(&(i as u16).to_le_bytes());
                if c.kind.is_fixed() {
                    e[15] = 0x01 | if c.kind.code() != 0x01 { 0x02 } else { 0 };
                    e[21..23].copy_from_slice(&fixed_off.to_le_bytes());
                    fixed_off += c.kind.size();
                } else {
                    e[7..9].copy_from_slice(&var_off.to_le_bytes());
                    e[15] = 0x02;
                    var_off += 1;
                }
                e[23..25].copy_from_slice(&c.kind.size().to_le_bytes());
                payload.extend_from_slice(&e);
            }
            for c in cols {
                let utf16: Vec<u8> = c.name.encode_utf16().flat_map(u16::to_le_bytes).collect();
                payload.extend_from_slice(&(utf16.len() as u16).to_le_bytes());
                payload.extend_from_slice(&utf16);
            }
        }
        let tdef_len = (payload.len() as u32) + 8;
        payload[0..4].copy_from_slice(&tdef_len.to_le_bytes());
        page[8..8 + payload.len()].copy_from_slice(&payload);
    }

    fn encode_row(&self, cols: &[ColSpec<'_>], cells: &[Cell<'_>]) -> Vec<u8> {
        let mut out = Vec::new();
        if self.jet3 {
            out.push(cols.len() as u8);
        } else {
            out.extend_from_slice(&(cols.len() as u16).to_le_bytes());
        }

        let mut null_mask = vec![0u8; cols.len().div_ceil(8)];
        for (i, (spec, cell)) in cols.iter().zip(cells.iter()).enumerate() {
            let present = match cell {
                Cell::Null => false,
                Cell::Bool(b) => *b,
                _ => true,
            };
            if present {
                null_mask[i / 8] |= 1 << (i % 8);
            }
            if spec.kind.is_fixed() {
                match cell {
                    Cell::Bool(_) => {}
                    Cell::Int16(v) => out.extend_from_slice(&v.to_le_bytes()),
                    Cell::Int32(v) => out.extend_from_slice(&v.to_le_bytes()),
                    Cell::Currency(v) => out.extend_from_slice(&v.to_le_bytes()),
                    Cell::Double(v) | Cell::DateTime(v) => out.extend_from_slice(&v.to_le_bytes()),
                    Cell::Null => out.resize(out.len() + usize::from(spec.kind.size()), 0),
                    _ => unreachable!(),
                }
            }
        }

        let num_var = cols.iter().filter(|c| !c.kind.is_fixed()).count();
        if num_var > 0 {
            let mut var_offsets = Vec::with_capacity(num_var + 1);
            for (spec, cell) in cols.iter().zip(cells.iter()) {
                if spec.kind.is_fixed() {
                    continue;
                }
                var_offsets.push(out.len());
                match cell {
                    Cell::Null => {}
                    Cell::Text(s) => {
                        if self.jet3 {
                            out.extend(s.chars().map(|ch| ch as u8));
                        } else {
                            out.extend(s.encode_utf16().flat_map(u16::to_le_bytes));
                        }
                    }
                    Cell::CompressedText(s) => {
                        out.extend_from_slice(&[0xFF, 0xFE]);
                        let mut in_compressed = true;
                        for unit in s.encode_utf16() {
                            if unit <= 0xFF && unit != 0 {
                                if !in_compressed {
                                    out.push(0x00);
                                    in_compressed = true;
                                }
                                out.push(unit as u8);
                            } else {
                                if in_compressed {
                                    out.push(0x00);
                                    in_compressed = false;
                                }
                                out.extend_from_slice(&unit.to_le_bytes());
                            }
                        }
                    }
                    Cell::MemoInline(s) => {
                        let text_bytes: Vec<u8> =
                            if self.jet3 { s.chars().map(|ch| ch as u8).collect() } else { s.encode_utf16().flat_map(u16::to_le_bytes).collect() };
                        let len_flags = (text_bytes.len() as u32) | 0x8000_0000;
                        out.extend_from_slice(&len_flags.to_le_bytes());
                        out.extend_from_slice(&0u32.to_le_bytes());
                        out.extend_from_slice(&0u32.to_le_bytes());
                        out.extend_from_slice(&text_bytes);
                    }
                    _ => unreachable!(),
                }
            }
            var_offsets.push(out.len()); // eod

            if self.jet3 {
                for &off in var_offsets.iter().rev() {
                    out.push((off & 0xFF) as u8);
                }
                // Simplified jump table for test rows > 256 bytes
                let pos_approx = out.len();
                let num_jumps = pos_approx.saturating_sub(1) / 256;
                for j in 0..num_jumps {
                    let threshold = (j + 1) * 256;
                    let jump_idx = var_offsets.iter().position(|&o| o >= threshold).unwrap_or(num_var) as u8;
                    out.push(jump_idx);
                }
                out.push(num_var as u8);
            } else {
                for &off in var_offsets.iter().rev() {
                    out.extend_from_slice(&(off as u16).to_le_bytes());
                }
                out.extend_from_slice(&(num_var as u16).to_le_bytes());
            }
        }

        out.extend_from_slice(&null_mask);
        out
    }

    fn write_data_page(&self, page: &mut [u8], tdef_page: u32, rows: &[Vec<u8>]) {
        let ps = self.page_size();
        page[0] = 0x01;
        page[1] = 0x01;
        page[4..8].copy_from_slice(&tdef_page.to_le_bytes());
        let (header_len, count_off) = if self.jet3 { (10usize, 8usize) } else { (14usize, 12usize) };
        page[count_off..count_off + 2].copy_from_slice(&(rows.len() as u16).to_le_bytes());

        let mut cursor = ps;
        for (i, row) in rows.iter().enumerate() {
            cursor -= row.len();
            page[cursor..cursor + row.len()].copy_from_slice(row);
            let off_pos = header_len + i * 2;
            page[off_pos..off_pos + 2].copy_from_slice(&(cursor as u16).to_le_bytes());
        }
    }
}

fn rc4_apply(key: &[u8], data: &[u8]) -> Vec<u8> {
    let mut s = [0u8; 256];
    for (i, slot) in s.iter_mut().enumerate() {
        *slot = i as u8;
    }
    let mut j = 0u8;
    for i in 0..256 {
        j = j.wrapping_add(s[i]).wrapping_add(key[i % key.len()]);
        s.swap(i, usize::from(j));
    }
    let mut out = Vec::with_capacity(data.len());
    let (mut i, mut j) = (0u8, 0u8);
    for &b in data {
        i = i.wrapping_add(1);
        j = j.wrapping_add(s[usize::from(i)]);
        s.swap(usize::from(i), usize::from(j));
        let k = s[usize::from(s[usize::from(i)].wrapping_add(s[usize::from(j)]))];
        out.push(b ^ k);
    }
    out
}

/// Builds a minimal valid 3-sector OLE2 Compound File containing `EncryptionInfo` and `EncryptedPackage` streams.
fn build_encrypted_cfb_accdb() -> Vec<u8> {
    let mut buf = vec![0u8; 2048];
    // Header (sector size = 512)
    buf[0..8].copy_from_slice(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]);
    buf[24..26].copy_from_slice(&0x003Eu16.to_le_bytes()); // minor
    buf[26..28].copy_from_slice(&0x0003u16.to_le_bytes()); // major v3
    buf[28..30].copy_from_slice(&0xFFFEu16.to_le_bytes()); // little-endian
    buf[30..32].copy_from_slice(&9u16.to_le_bytes()); // 512-byte sectors
    buf[32..34].copy_from_slice(&6u16.to_le_bytes()); // 64-byte mini sectors
    buf[44..48].copy_from_slice(&1u32.to_le_bytes()); // 1 FAT sector
    buf[48..52].copy_from_slice(&1u32.to_le_bytes()); // first directory sector = 1
    buf[56..60].copy_from_slice(&4096u32.to_le_bytes()); // mini stream cutoff
    buf[60..64].copy_from_slice(&0xFFFF_FFFEu32.to_le_bytes()); // no miniFAT
    buf[68..72].copy_from_slice(&0xFFFF_FFFEu32.to_le_bytes()); // no DIFAT
    buf[76..80].copy_from_slice(&0u32.to_le_bytes()); // DIFAT[0] = sector 0
    for i in 1..109 {
        let off = 76 + i * 4;
        buf[off..off + 4].copy_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
    }

    // Sector 0 (offset 512): FAT
    let fat = &mut buf[512..1024];
    fat[0..4].copy_from_slice(&0xFFFF_FFFDu32.to_le_bytes()); // sector 0 = FATSECT
    fat[4..8].copy_from_slice(&0xFFFF_FFFEu32.to_le_bytes()); // sector 1 = ENDOFCHAIN (Directory)
    fat[8..12].copy_from_slice(&0xFFFF_FFFEu32.to_le_bytes()); // sector 2 = ENDOFCHAIN (EncryptedPackage)
    for i in 3..128 {
        fat[i * 4..i * 4 + 4].copy_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
    }

    // Sector 1 (offset 1024): Directory entries (128 bytes each)
    let write_dir = |slot: &mut [u8], name: &str, obj_type: u8, left: u32, right: u32, child: u32, start_sec: u32, size: u32| {
        let utf16: Vec<u8> = name.encode_utf16().chain(std::iter::once(0)).flat_map(u16::to_le_bytes).collect();
        slot[..utf16.len()].copy_from_slice(&utf16);
        slot[64..66].copy_from_slice(&(utf16.len() as u16).to_le_bytes());
        slot[66] = obj_type;
        slot[67] = 1; // black
        slot[68..72].copy_from_slice(&left.to_le_bytes());
        slot[72..76].copy_from_slice(&right.to_le_bytes());
        slot[76..80].copy_from_slice(&child.to_le_bytes());
        slot[116..120].copy_from_slice(&start_sec.to_le_bytes());
        slot[120..124].copy_from_slice(&size.to_le_bytes());
    };
    let dir = &mut buf[1024..1536];
    let no = 0xFFFF_FFFFu32;
    write_dir(&mut dir[0..128], "Root Entry", 5, no, no, 1, 0xFFFF_FFFE, 0);
    write_dir(&mut dir[128..256], "EncryptionInfo", 2, no, 2, no, 2, 16);
    write_dir(&mut dir[256..384], "EncryptedPackage", 2, no, no, no, 2, 16);
    buf
}

fn sample_jet4_mdb() -> Vec<u8> {
    let mut db = DbBuilder::jet4();
    db.add_table(TableSpec {
        name: "Customers",
        obj_type: 1,
        flags: 0,
        cols: vec![
            ColSpec { name: "ID", kind: ColKind::Int32 },
            ColSpec { name: "FirstName", kind: ColKind::Text },
            ColSpec { name: "LastName", kind: ColKind::Text },
            ColSpec { name: "EmailAddress", kind: ColKind::Text },
            ColSpec { name: "Active", kind: ColKind::Bool },
            ColSpec { name: "Balance", kind: ColKind::Currency },
            ColSpec { name: "Joined", kind: ColKind::DateTime },
            ColSpec { name: "Notes", kind: ColKind::Memo },
        ],
        rows: vec![
            vec![
                Cell::Int32(101),
                Cell::CompressedText("Ada"),
                Cell::CompressedText("Lovelace"),
                Cell::Text("ada@example.org"),
                Cell::Bool(true),
                Cell::Currency(125_000),
                Cell::DateTime(45_000.0),
                Cell::MemoInline("VIP — Zürich"),
            ],
            vec![
                Cell::Int32(102),
                Cell::CompressedText("René"),
                Cell::Null,
                Cell::Text("rene@example.org"),
                Cell::Bool(false),
                Cell::Null,
                Cell::DateTime(45_000.5),
                Cell::Null,
            ],
        ],
        include_deleted_dummy: true,
        with_usage_map: true,
    });
    db.add_table(TableSpec {
        name: "NewsletterSubscribers",
        obj_type: 1,
        flags: 0,
        cols: vec![
            ColSpec { name: "CustCode", kind: ColKind::Text },
            ColSpec { name: "First", kind: ColKind::Text },
            ColSpec { name: "Last", kind: ColKind::Text },
            ColSpec { name: "Company", kind: ColKind::Text },
            ColSpec { name: "City", kind: ColKind::Text },
            ColSpec { name: "State", kind: ColKind::Text },
            ColSpec { name: "ZIP", kind: ColKind::Text },
            ColSpec { name: "Score", kind: ColKind::Double },
        ],
        rows: vec![vec![
            Cell::CompressedText("SUB-1"),
            Cell::CompressedText("Grace"),
            Cell::CompressedText("Hopper"),
            Cell::CompressedText("Compiler Guild"),
            Cell::CompressedText("New York"),
            Cell::CompressedText("NY"),
            Cell::CompressedText("10001"),
            Cell::Double(98.5),
        ]],
        include_deleted_dummy: false,
        with_usage_map: true,
    });
    db.add_table(TableSpec {
        name: "~TMPCLP1234",
        obj_type: 1,
        flags: 0,
        cols: vec![ColSpec { name: "X", kind: ColKind::Int16 }],
        rows: vec![vec![Cell::Int16(1)]],
        include_deleted_dummy: false,
        with_usage_map: false,
    });
    db.build()
}

fn sample_ace_accdb() -> Vec<u8> {
    let mut db = DbBuilder::ace(0x05);
    db.add_table(TableSpec {
        name: "Contacts",
        obj_type: 1,
        flags: 0,
        cols: vec![
            ColSpec { name: "FirstName", kind: ColKind::Text },
            ColSpec { name: "LastName", kind: ColKind::Text },
            ColSpec { name: "City", kind: ColKind::Text },
            ColSpec { name: "Email", kind: ColKind::Text },
            ColSpec { name: "Subscribed", kind: ColKind::Bool },
        ],
        rows: vec![
            vec![Cell::Text("Haruto"), Cell::Text("Sato"), Cell::Text("Tokyo 東京"), Cell::Text("haruto@example.jp"), Cell::Bool(true)],
            vec![
                Cell::CompressedText("Clara"),
                Cell::CompressedText("Silva"),
                Cell::CompressedText("São Paulo"),
                Cell::CompressedText("clara@example.br"),
                Cell::Bool(false),
            ],
        ],
        include_deleted_dummy: false,
        with_usage_map: true,
    });
    db.add_table(TableSpec {
        name: "Events",
        obj_type: 1,
        flags: 0,
        cols: vec![ColSpec { name: "Title", kind: ColKind::Text }, ColSpec { name: "Seats", kind: ColKind::Int32 }],
        rows: vec![vec![Cell::Text("Spring Gala"), Cell::Int32(250)]],
        include_deleted_dummy: false,
        with_usage_map: false,
    });
    db.build()
}

fn sample_jet3_mdb() -> Vec<u8> {
    let mut db = DbBuilder::jet3();
    db.add_table(TableSpec {
        name: "Members",
        obj_type: 1,
        flags: 0,
        cols: vec![
            ColSpec { name: "MemberId", kind: ColKind::Int32 },
            ColSpec { name: "Name", kind: ColKind::Text },
            ColSpec { name: "Active", kind: ColKind::Bool },
        ],
        rows: vec![vec![Cell::Int32(7), Cell::Text("Café Club"), Cell::Bool(true)]],
        include_deleted_dummy: false,
        with_usage_map: true,
    });
    db.build()
}

// ---------------------------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------------------------

#[test]
fn lists_user_tables_and_excludes_system_and_temp_tables() {
    let mdb = sample_jet4_mdb();
    assert_eq!(access::inspect_format(&mdb).unwrap(), AccessFormat::Jet4);
    assert_eq!(merge::list_access_tables(&mdb).unwrap(), vec!["Customers".to_owned(), "NewsletterSubscribers".to_owned()]);

    let accdb = sample_ace_accdb();
    assert_eq!(access::inspect_format(&accdb).unwrap(), AccessFormat::Ace(0x05));
    assert_eq!(Recipients::list_access_tables(&accdb).unwrap(), vec!["Contacts".to_owned(), "Events".to_owned()]);
}

#[test]
fn reads_jet4_mdb_types_nulls_and_deleted_rows() {
    let mdb = sample_jet4_mdb();
    let recipients = Recipients::from_access_bytes(&mdb, None, Some("list.mdb".into())).unwrap();
    assert_eq!(recipients.source.as_deref(), Some("list.mdb"));
    assert_eq!(recipients.columns, ["ID", "FirstName", "LastName", "EmailAddress", "Active", "Balance", "Joined", "Notes"]);
    assert_eq!(recipients.rows.len(), 2, "deleted slot must be skipped");

    assert_eq!(recipients.value(0, "ID").as_deref(), Some("101"));
    assert_eq!(recipients.value(0, "First Name").as_deref(), Some("Ada"));
    assert_eq!(recipients.value(0, "Last Name").as_deref(), Some("Lovelace"));
    assert_eq!(recipients.value(0, "Email").as_deref(), Some("ada@example.org"));
    assert_eq!(recipients.value(0, "Active").as_deref(), Some("TRUE"));
    assert_eq!(recipients.value(0, "Balance").as_deref(), Some("12.5"));
    assert_eq!(recipients.value(0, "Joined").as_deref(), Some("2023-03-15"));
    assert_eq!(recipients.value(0, "Notes").as_deref(), Some("VIP — Zürich"));

    assert_eq!(recipients.value(1, "First Name").as_deref(), Some("René"));
    assert_eq!(recipients.value(1, "Last Name").as_deref(), Some(""));
    assert_eq!(recipients.value(1, "Active").as_deref(), Some("FALSE"));
    assert_eq!(recipients.value(1, "Balance").as_deref(), Some(""));
    assert_eq!(recipients.value(1, "Joined").as_deref(), Some("2023-03-15 12:00:00"));
    assert_eq!(recipients.value(1, "Notes").as_deref(), Some(""));
}

#[test]
fn selects_specific_table_and_maps_fields_in_recipients_flow() {
    let mdb = sample_jet4_mdb();
    let mut recipients = Recipients::from_access_bytes(&mdb, Some("newslettersubscribers"), None).unwrap();
    assert_eq!(recipients.rows.len(), 1);
    assert_eq!(recipients.value(0, "Recipient Name").as_deref(), Some("Grace Hopper"));
    assert_eq!(recipients.value(0, "Address Block").as_deref(), Some("Grace Hopper\nCompiler Guild\nNew York, NY 10001"));
    assert_eq!(recipients.value(0, "Score").as_deref(), Some("98.5"));

    let mut mapping = BTreeMap::new();
    mapping.insert("CustCode".to_owned(), "Account Code".to_owned());
    assert_eq!(recipients.map_fields(&mapping), 1);
    assert_eq!(recipients.value(0, "Account Code").as_deref(), Some("SUB-1"));
}

#[test]
fn reads_ace_accdb_and_jet3_mdb_via_path_dispatch() {
    let dir = tempfile::tempdir().unwrap();
    let accdb_path = dir.path().join("contacts.accdb");
    std::fs::write(&accdb_path, sample_ace_accdb()).unwrap();

    assert_eq!(merge::list_access_tables_path(&accdb_path).unwrap(), vec!["Contacts", "Events"]);

    let from_dispatch = MailMergeState::from_path(&accdb_path).unwrap();
    assert_eq!(from_dispatch.rows.len(), 2);
    assert_eq!(from_dispatch.value(0, "Recipient Name").as_deref(), Some("Haruto Sato"));
    assert_eq!(from_dispatch.value(0, "City").as_deref(), Some("Tokyo 東京"));
    assert_eq!(from_dispatch.value(1, "City").as_deref(), Some("São Paulo"));
    assert_eq!(from_dispatch.value(1, "Subscribed").as_deref(), Some("FALSE"));
    assert_eq!(from_dispatch.source.as_deref(), Some("contacts.accdb (Contacts)"));

    let events = Recipients::from_access_path(&accdb_path, Some("Events")).unwrap();
    assert_eq!(events.value(0, "Title").as_deref(), Some("Spring Gala"));
    assert_eq!(events.value(0, "Seats").as_deref(), Some("250"));

    let jet3_path = dir.path().join("legacy.mdb");
    std::fs::write(&jet3_path, sample_jet3_mdb()).unwrap();
    assert_eq!(access::inspect_format(&std::fs::read(&jet3_path).unwrap()).unwrap(), AccessFormat::Jet3);
    let legacy = Recipients::from_path(&jet3_path).unwrap();
    assert_eq!(legacy.value(0, "MemberId").as_deref(), Some("7"));
    assert_eq!(legacy.value(0, "Name").as_deref(), Some("Café Club"));
    assert_eq!(legacy.value(0, "Active").as_deref(), Some("TRUE"));
}

#[test]
fn reports_clear_errors_for_encrypted_unsupported_corrupt_and_missing_tables() {
    // 1. Office EncryptedPackage CFB .accdb
    let cfb = build_encrypted_cfb_accdb();
    let err = Recipients::from_access_bytes(&cfb, None, None).unwrap_err();
    assert!(err.to_lowercase().contains("encrypted") || err.to_lowercase().contains("password"), "unexpected error: {err}");

    // 2. Jet 4 encrypted/encoded .mdb (non-zero db_key in RC4 header + scrambled page 2)
    let mut enc_mdb = sample_jet4_mdb();
    let mut dec_hdr = [0u8; 128];
    dec_hdr[0x26..0x2A].copy_from_slice(&0x1234_5678u32.to_le_bytes());
    let enc_hdr = rc4_apply(&[0xC7, 0xDA, 0x39, 0x6B], &dec_hdr);
    enc_mdb[0x18..0x98].copy_from_slice(&enc_hdr);
    enc_mdb[2 * 4096] = 0xAA;
    let err = access::list_tables(&enc_mdb).unwrap_err();
    assert!(err.to_lowercase().contains("encrypted") || err.to_lowercase().contains("password"), "unexpected error: {err}");

    // 3. Unsupported Jet / ACE version
    let mut bad_ver = vec![0u8; 4096 * 3];
    bad_ver[0..4].copy_from_slice(&[0x00, 0x01, 0x00, 0x00]);
    bad_ver[4..20].copy_from_slice(b"Standard ACE DB\0");
    bad_ver[20..24].copy_from_slice(&0x10u32.to_le_bytes());
    let err = access::list_tables(&bad_ver).unwrap_err();
    assert!(err.contains("Unsupported Access ACE database version 0x10"), "unexpected error: {err}");

    let dir = tempfile::tempdir().unwrap();
    let bad_path = dir.path().join("future.accdb");
    std::fs::write(&bad_path, &bad_ver).unwrap();
    let path_err = Recipients::from_access_path(&bad_path, None).unwrap_err();
    assert!(
        path_err.contains("Unsupported Access ACE database version 0x10")
            && (path_err.contains("ODBC") || path_err.contains("Microsoft Access Database Engine")),
        "unexpected path error: {path_err}"
    );

    // 4. Truncated file
    let mdb = sample_jet4_mdb();
    let trunc_err = access::list_tables(&mdb[..5000]).unwrap_err();
    assert!(trunc_err.to_lowercase().contains("truncated"), "unexpected error: {trunc_err}");

    // 5. Empty / garbage file
    assert!(access::list_tables(&[]).unwrap_err().to_lowercase().contains("empty"));
    assert!(access::list_tables(b"not an access database").unwrap_err().to_lowercase().contains("not a valid"));

    // 6. Missing table name lists available tables
    let missing_err = Recipients::from_access_bytes(&mdb, Some("NoSuchTable"), None).unwrap_err();
    assert!(
        missing_err.contains("NoSuchTable") && missing_err.contains("Customers") && missing_err.contains("NewsletterSubscribers"),
        "unexpected missing table error: {missing_err}"
    );
}
