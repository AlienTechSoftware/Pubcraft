//! Clean-room, safe-Rust reader for Microsoft Access (`.mdb` and `.accdb`) databases.
//!
//! Supports Jet 3 (Access 97), Jet 4 (Access 2000–2003), and ACE (Access 2007+)
//! unencrypted database pages, listing user tables from `MSysObjects` and reading
//! table definitions and data rows into string records for mail-merge recipients.

use std::collections::BTreeSet;
use std::fmt;
use std::path::Path;

use chrono::{Duration, NaiveDate, NaiveTime};
use craft_cfb::CompoundFile;

/// File extensions recognized as Microsoft Access databases.
pub const ACCESS_EXTENSIONS: [&str; 2] = ["accdb", "mdb"];

const PAGE_MAGIC: [u8; 4] = [0x00, 0x01, 0x00, 0x00];
const JET_SIG: &[u8; 16] = b"Standard Jet DB\0";
const ACE_SIG: &[u8; 16] = b"Standard ACE DB\0";
const CFB_SIG: [u8; 8] = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];
const JET4_HEADER_RC4_KEY: [u8; 4] = [0xC7, 0xDA, 0x39, 0x6B];

const JET3_PAGE_SIZE: usize = 2048;
const JET4_PAGE_SIZE: usize = 4096;
const MSYS_OBJECTS_PAGE: u32 = 2;
const MAX_TDEF_PAGES: usize = 1024;
const MAX_LVAL_HOPS: usize = 1024;
const MAX_OVERFLOW_HOPS: usize = 4;

/// Returns `true` if `path` has an `.mdb` or `.accdb` extension (case-insensitive).
pub fn is_access_path(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|ext| ACCESS_EXTENSIONS.iter().any(|k| ext.eq_ignore_ascii_case(k)))
}

/// Detected Microsoft Access file format variant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccessFormat {
    /// Microsoft Jet 3.x (Access 97, `.mdb`, 2048-byte pages).
    Jet3,
    /// Microsoft Jet 4.0 (Access 2000–2003, `.mdb`, 4096-byte pages).
    Jet4,
    /// Microsoft Access Database Engine / ACE (Access 2007+, `.accdb`, 4096-byte pages).
    Ace(u32),
}

impl AccessFormat {
    /// Page size in bytes for this database format.
    pub const fn page_size(self) -> usize {
        match self {
            Self::Jet3 => JET3_PAGE_SIZE,
            Self::Jet4 | Self::Ace(_) => JET4_PAGE_SIZE,
        }
    }

    const fn is_jet3(self) -> bool {
        matches!(self, Self::Jet3)
    }
}

impl fmt::Display for AccessFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Jet3 => f.write_str("Access 97 (Jet 3)"),
            Self::Jet4 => f.write_str("Access 2000–2003 (Jet 4)"),
            Self::Ace(v) => write!(f, "Access 2007+ (ACE v{v})"),
        }
    }
}

/// A parsed table from an Access database.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccessTable {
    pub name: String,
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

impl AccessTable {
    /// Converts this table into a header row followed by data rows for [`crate::merge::MailMergeState::load`].
    pub fn into_records(self) -> Vec<Vec<String>> {
        let mut records = Vec::with_capacity(self.rows.len() + 1);
        records.push(self.columns);
        records.extend(self.rows);
        records
    }
}

#[derive(Debug)]
enum AccessError {
    Invalid(String),
    Encrypted(String),
    UnsupportedVariant(String),
    MissingTable(String),
}

impl AccessError {
    fn into_message(self) -> String {
        match self {
            Self::Invalid(m) | Self::Encrypted(m) | Self::UnsupportedVariant(m) | Self::MissingTable(m) => m,
        }
    }
}

/// Inspects the header and catalog page of an Access database buffer.
pub fn inspect_format(bytes: &[u8]) -> Result<AccessFormat, String> {
    inspect_header(bytes).map_err(AccessError::into_message)
}

fn inspect_header(bytes: &[u8]) -> Result<AccessFormat, AccessError> {
    if bytes.is_empty() {
        return Err(AccessError::Invalid("The Access database file is empty.".to_owned()));
    }
    if bytes.starts_with(&CFB_SIG) {
        if let Ok(cfb) = CompoundFile::open(bytes)
            && (cfb.has_stream("EncryptionInfo") || cfb.has_stream("EncryptedPackage"))
        {
            return Err(AccessError::Encrypted(
                "This Access database (.accdb) is encrypted or password-protected (Office EncryptedPackage). Remove the database password in Microsoft Access and try again."
                    .to_owned(),
            ));
        }
        return Err(AccessError::Invalid(
            "This file is an OLE2 Compound Document, not an unencrypted Microsoft Access (.mdb or .accdb) database.".to_owned(),
        ));
    }
    if bytes.starts_with(b"PK\x03\x04") {
        return Err(AccessError::Invalid("This file is a ZIP/OpenXML archive, not a Microsoft Access (.mdb or .accdb) database.".to_owned()));
    }
    if bytes.len() < 32 || bytes[..4] != PAGE_MAGIC {
        return Err(AccessError::Invalid("This file is not a valid Microsoft Access (.mdb or .accdb) database.".to_owned()));
    }

    let sig = &bytes[0x04..0x14];
    let ver = u32::from_le_bytes([bytes[0x14], bytes[0x15], bytes[0x16], bytes[0x17]]);
    let fmt = if sig == JET_SIG {
        match ver {
            0x00 => AccessFormat::Jet3,
            0x01 => AccessFormat::Jet4,
            other => {
                return Err(AccessError::UnsupportedVariant(format!(
                    "Unsupported Jet database version 0x{other:02X}. Only Jet 3 (.mdb) and Jet 4 (.mdb) are supported."
                )));
            }
        }
    } else if sig == ACE_SIG {
        match ver {
            0x02..=0x06 => AccessFormat::Ace(ver),
            other => {
                return Err(AccessError::UnsupportedVariant(format!("Unsupported Access ACE database version 0x{other:02X}.")));
            }
        }
    } else {
        return Err(AccessError::Invalid("This file does not carry a Microsoft Access Jet or ACE database header.".to_owned()));
    };

    let page_size = fmt.page_size();
    if bytes.len() < 3 * page_size {
        return Err(AccessError::Invalid("The Access database is truncated or incomplete (missing MSysObjects catalog page).".to_owned()));
    }

    let page2 = &bytes[2 * page_size..2 * page_size + 2];
    if !fmt.is_jet3() && bytes.len() >= 0x98 && !bytes[0x18..0x98].iter().all(|&b| b == 0) {
        let dec = rc4_apply(&JET4_HEADER_RC4_KEY, &bytes[0x18..0x98]);
        let db_key = u32::from_le_bytes([dec[0x26], dec[0x27], dec[0x28], dec[0x29]]);
        if db_key != 0 && page2 != [0x02, 0x01] {
            return Err(AccessError::Encrypted(format!(
                "This {fmt} database is encrypted or password-protected. Remove the database password or encoding in Microsoft Access and try again."
            )));
        }
    }

    if page2 != [0x02, 0x01] {
        return Err(AccessError::UnsupportedVariant(format!(
            "This {fmt} database is encrypted, uses an unsupported page encoding, or has a damaged MSysObjects catalog."
        )));
    }

    Ok(fmt)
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

#[derive(Clone, Debug)]
struct ColumnDef {
    col_type: u8,
    col_num: usize,
    offset_var: usize,
    col_id: usize,
    scale: u8,
    flags: u8,
    offset_fixed: usize,
    col_size: usize,
    name: String,
}

impl ColumnDef {
    const fn is_fixed(&self) -> bool {
        (self.flags & 0x01) != 0
    }
}

#[derive(Clone, Debug)]
struct TableDef {
    tdef_page: u32,
    num_var_cols: usize,
    used_pages_ptr: u32,
    columns: Vec<ColumnDef>,
}

#[derive(Clone, Debug)]
struct CatalogEntry {
    name: String,
    tdef_page: u32,
    obj_type: i16,
}

struct Db<'a> {
    bytes: &'a [u8],
    fmt: AccessFormat,
    page_size: usize,
    num_pages: usize,
}

impl<'a> Db<'a> {
    fn open(bytes: &'a [u8]) -> Result<Self, AccessError> {
        let fmt = inspect_header(bytes)?;
        let page_size = fmt.page_size();
        let num_pages = bytes.len() / page_size;
        Ok(Self { bytes, fmt, page_size, num_pages })
    }

    fn page(&self, page_num: u32) -> Option<&'a [u8]> {
        let idx = usize::try_from(page_num).ok()?;
        if idx >= self.num_pages {
            return None;
        }
        let start = idx * self.page_size;
        self.bytes.get(start..start + self.page_size)
    }

    fn read_tdef(&self, start_page: u32) -> Result<TableDef, AccessError> {
        let mut buf = Vec::new();
        let mut seen = BTreeSet::new();
        let mut cur = start_page;
        for _ in 0..MAX_TDEF_PAGES {
            if cur == 0 || !seen.insert(cur) {
                break;
            }
            let page = self.page(cur).ok_or_else(|| AccessError::Invalid(format!("Table definition references out-of-range page {cur}.")))?;
            if page[0] != 0x02 || page[1] != 0x01 {
                return Err(AccessError::UnsupportedVariant(format!(
                    "Page {cur} is not a readable table definition page (header {:02X} {:02X}).",
                    page[0], page[1]
                )));
            }
            buf.extend_from_slice(&page[8..]);
            cur = u32_le(page, 4).unwrap_or(0);
        }

        if self.fmt.is_jet3() { self.parse_tdef_jet3(start_page, &buf) } else { self.parse_tdef_jet4(start_page, &buf) }
    }

    fn parse_tdef_jet3(&self, tdef_page: u32, buf: &[u8]) -> Result<TableDef, AccessError> {
        if buf.len() < 0x23 {
            return Err(AccessError::Invalid("Truncated Jet 3 table definition.".to_owned()));
        }
        let num_var_cols = usize::from(u16_le(buf, 0x0F).unwrap_or(0));
        let num_cols = usize::from(u16_le(buf, 0x11).unwrap_or(0));
        let num_real_idxs = usize::try_from(u32_le(buf, 0x17).unwrap_or(0)).unwrap_or(usize::MAX);
        let used_pages_ptr = u32_le(buf, 0x1B).unwrap_or(0);

        let mut pos =
            0x23usize.checked_add(num_real_idxs.saturating_mul(8)).ok_or_else(|| AccessError::Invalid("Corrupt Jet 3 index count.".to_owned()))?;
        let cols_bytes = num_cols.checked_mul(18).ok_or_else(|| AccessError::Invalid("Corrupt Jet 3 column count.".to_owned()))?;
        if pos.saturating_add(cols_bytes) > buf.len() {
            return Err(AccessError::Invalid("Truncated Jet 3 column definitions.".to_owned()));
        }

        let mut columns = Vec::with_capacity(num_cols);
        for _ in 0..num_cols {
            let e = &buf[pos..pos + 18];
            pos += 18;
            columns.push(ColumnDef {
                col_type: e[0],
                col_num: usize::from(u16_le(e, 1).unwrap_or(0)),
                offset_var: usize::from(u16_le(e, 3).unwrap_or(0)),
                col_id: usize::from(u16_le(e, 5).unwrap_or(0)),
                scale: e[10],
                flags: e[13],
                offset_fixed: usize::from(u16_le(e, 14).unwrap_or(0)),
                col_size: usize::from(u16_le(e, 16).unwrap_or(0)),
                name: String::new(),
            });
        }

        for col in &mut columns {
            let len = usize::from(*buf.get(pos).ok_or_else(|| AccessError::Invalid("Truncated Jet 3 column names.".to_owned()))?);
            pos += 1;
            let raw = buf.get(pos..pos + len).ok_or_else(|| AccessError::Invalid("Truncated Jet 3 column name bytes.".to_owned()))?;
            pos += len;
            col.name = decode_win1252(raw);
        }

        columns.sort_by_key(|c| (c.col_id, c.col_num));
        Ok(TableDef { tdef_page, num_var_cols, used_pages_ptr, columns })
    }

    fn parse_tdef_jet4(&self, tdef_page: u32, buf: &[u8]) -> Result<TableDef, AccessError> {
        if buf.len() < 0x37 {
            return Err(AccessError::Invalid("Truncated Jet 4/ACE table definition.".to_owned()));
        }
        let num_var_cols = usize::from(u16_le(buf, 0x23).unwrap_or(0));
        let num_cols = usize::from(u16_le(buf, 0x25).unwrap_or(0));
        let num_real_idxs = usize::try_from(u32_le(buf, 0x2B).unwrap_or(0)).unwrap_or(usize::MAX);
        let used_pages_ptr = u32_le(buf, 0x2F).unwrap_or(0);

        let mut pos = 0x37usize
            .checked_add(num_real_idxs.saturating_mul(12))
            .ok_or_else(|| AccessError::Invalid("Corrupt Jet 4/ACE index count.".to_owned()))?;
        let cols_bytes = num_cols.checked_mul(25).ok_or_else(|| AccessError::Invalid("Corrupt Jet 4/ACE column count.".to_owned()))?;
        if pos.saturating_add(cols_bytes) > buf.len() {
            return Err(AccessError::Invalid("Truncated Jet 4/ACE column definitions.".to_owned()));
        }

        let mut columns = Vec::with_capacity(num_cols);
        for _ in 0..num_cols {
            let e = &buf[pos..pos + 25];
            pos += 25;
            columns.push(ColumnDef {
                col_type: e[0],
                col_num: usize::from(u16_le(e, 5).unwrap_or(0)),
                offset_var: usize::from(u16_le(e, 7).unwrap_or(0)),
                col_id: usize::from(u16_le(e, 9).unwrap_or(0)),
                scale: e[12],
                flags: e[15],
                offset_fixed: usize::from(u16_le(e, 21).unwrap_or(0)),
                col_size: usize::from(u16_le(e, 23).unwrap_or(0)),
                name: String::new(),
            });
        }

        for col in &mut columns {
            let len = usize::from(u16_le(buf, pos).ok_or_else(|| AccessError::Invalid("Truncated Jet 4/ACE column name length.".to_owned()))?);
            pos += 2;
            let raw = buf.get(pos..pos + len).ok_or_else(|| AccessError::Invalid("Truncated Jet 4/ACE column name bytes.".to_owned()))?;
            pos += len;
            col.name = decode_utf16le(raw);
        }

        columns.sort_by_key(|c| (c.col_id, c.col_num));
        Ok(TableDef { tdef_page, num_var_cols, used_pages_ptr, columns })
    }

    fn read_page_row_slice(&self, page_num: u32, row_idx: usize) -> Option<&'a [u8]> {
        let page = self.page(page_num)?;
        if page[0] != 0x01 {
            return None;
        }
        let (header_len, count_off) = if self.fmt.is_jet3() { (10usize, 8usize) } else { (14usize, 12usize) };
        let num_rows = usize::from(u16_le(page, count_off)?);
        if row_idx >= num_rows || header_len + (row_idx + 1) * 2 > self.page_size {
            return None;
        }
        let mut prev_end = self.page_size;
        for i in 0..=row_idx {
            let entry = u16_le(page, header_len + i * 2)?;
            let start = usize::from(entry & 0x0FFF);
            let is_deleted = (entry & 0x8000) != 0;
            if i == row_idx {
                if is_deleted || start < header_len + num_rows * 2 || start > prev_end || prev_end > self.page_size {
                    return None;
                }
                return page.get(start..prev_end);
            }
            if start >= header_len + num_rows * 2 && start <= prev_end {
                prev_end = start;
            }
        }
        None
    }

    fn resolve_row_bytes(&self, page_num: u32, row_idx: usize) -> Option<&'a [u8]> {
        let mut cur_page = page_num;
        let mut cur_row = row_idx;
        for _ in 0..MAX_OVERFLOW_HOPS {
            let page = self.page(cur_page)?;
            if page[0] != 0x01 {
                return None;
            }
            let (header_len, count_off) = if self.fmt.is_jet3() { (10usize, 8usize) } else { (14usize, 12usize) };
            let num_rows = usize::from(u16_le(page, count_off)?);
            if cur_row >= num_rows || header_len + (cur_row + 1) * 2 > self.page_size {
                return None;
            }
            let entry = u16_le(page, header_len + cur_row * 2)?;
            let is_deleted = (entry & 0x8000) != 0;
            if is_deleted {
                return None;
            }
            let slice = self.read_page_row_slice(cur_page, cur_row)?;
            if (entry & 0x4000) != 0 {
                let ptr = u32_le(slice, 0)?;
                cur_row = usize::try_from(ptr & 0xFF).ok()?;
                cur_page = ptr >> 8;
                continue;
            }
            return Some(slice);
        }
        None
    }

    fn collect_data_pages(&self, tdef: &TableDef) -> Vec<u32> {
        if tdef.used_pages_ptr != 0
            && let Some(pages) = self.read_usage_map(tdef.used_pages_ptr, tdef.tdef_page)
        {
            return pages;
        }
        let mut pages = Vec::new();
        for p in 1..self.num_pages {
            let p_u32 = p as u32;
            if let Some(page) = self.page(p_u32)
                && page[0] == 0x01
                && u32_le(page, 4) == Some(tdef.tdef_page)
            {
                pages.push(p_u32);
            }
        }
        pages
    }

    fn read_usage_map(&self, ptr: u32, tdef_page: u32) -> Option<Vec<u32>> {
        let row = usize::try_from(ptr & 0xFF).ok()?;
        let page = ptr >> 8;
        let map = self.read_page_row_slice(page, row)?;
        let kind = *map.first()?;
        let mut out = Vec::new();
        match kind {
            0x00 => {
                let start_page = u32_le(map, 1)?;
                for (byte_idx, &byte) in map[5..].iter().enumerate() {
                    if byte == 0 {
                        continue;
                    }
                    for bit in 0..8 {
                        if (byte & (1 << bit)) != 0 {
                            let cand = start_page + (byte_idx * 8 + bit) as u32;
                            if let Some(p) = self.page(cand)
                                && p[0] == 0x01
                                && u32_le(p, 4) == Some(tdef_page)
                            {
                                out.push(cand);
                            }
                        }
                    }
                }
                Some(out)
            }
            0x01 => {
                let bits_per_page = (self.page_size.saturating_sub(8)) * 8;
                for (chunk_idx, &chunk) in map[1..].as_chunks::<4>().0.iter().enumerate() {
                    let bmp_page_num = u32::from_le_bytes(chunk);
                    if bmp_page_num == 0 {
                        continue;
                    }
                    let Some(bmp_page) = self.page(bmp_page_num) else { continue };
                    if bmp_page[0] != 0x05 {
                        continue;
                    }
                    let base = chunk_idx * bits_per_page;
                    for (byte_idx, &byte) in bmp_page[8..].iter().enumerate() {
                        if byte == 0 {
                            continue;
                        }
                        for bit in 0..8 {
                            if (byte & (1 << bit)) != 0 {
                                let cand = (base + byte_idx * 8 + bit) as u32;
                                if let Some(p) = self.page(cand)
                                    && p[0] == 0x01
                                    && u32_le(p, 4) == Some(tdef_page)
                                {
                                    out.push(cand);
                                }
                            }
                        }
                    }
                }
                Some(out)
            }
            _ => None,
        }
    }

    fn read_table_rows(&self, tdef: &TableDef, max_rows: usize) -> Vec<Vec<String>> {
        let mut rows = Vec::new();
        let data_pages = self.collect_data_pages(tdef);
        let count_off = if self.fmt.is_jet3() { 8 } else { 12 };
        for page_num in data_pages {
            let Some(page) = self.page(page_num) else { continue };
            let num_rows = usize::from(u16_le(page, count_off).unwrap_or(0));
            for row_idx in 0..num_rows {
                if rows.len() >= max_rows {
                    return rows;
                }
                let Some(raw) = self.resolve_row_bytes(page_num, row_idx) else { continue };
                if let Some(decoded) = self.decode_row(tdef, raw) {
                    rows.push(decoded);
                }
            }
        }
        rows
    }

    fn decode_row(&self, tdef: &TableDef, raw: &[u8]) -> Option<Vec<String>> {
        let (row_cols, fixed_base, null_mask, var_offsets) =
            if self.fmt.is_jet3() { self.crack_row_jet3(tdef, raw)? } else { self.crack_row_jet4(tdef, raw)? };

        let mut values = Vec::with_capacity(tdef.columns.len());
        for col in &tdef.columns {
            if col.col_num >= row_cols {
                values.push(String::new());
                continue;
            }
            let byte = col.col_num / 8;
            let bit = col.col_num % 8;
            let present = null_mask.get(byte).is_some_and(|&b| (b & (1 << bit)) != 0);

            if col.col_type == 0x01 {
                values.push(if present { "TRUE" } else { "FALSE" }.to_owned());
                continue;
            }
            if !present {
                values.push(String::new());
                continue;
            }

            let slice = if col.is_fixed() {
                let start = fixed_base.checked_add(col.offset_fixed)?;
                let end = start.checked_add(col.col_size)?;
                raw.get(start..end)?
            } else {
                let start = *var_offsets.get(col.offset_var)?;
                let end = *var_offsets.get(col.offset_var + 1)?;
                if start > end || end > raw.len() { &[] } else { &raw[start..end] }
            };
            values.push(self.decode_field(col, slice));
        }
        Some(values)
    }

    fn crack_row_jet3<'r>(&self, tdef: &TableDef, raw: &'r [u8]) -> Option<(usize, usize, &'r [u8], Vec<usize>)> {
        let row_cols = usize::from(*raw.first()?);
        let null_len = row_cols.div_ceil(8);
        if raw.len() < 1 + null_len {
            return None;
        }
        let null_start = raw.len() - null_len;
        let null_mask = &raw[null_start..];
        let mut var_offsets = Vec::new();
        if tdef.num_var_cols > 0 && null_start > 1 {
            let pos = null_start - 1;
            let row_var_cols = usize::from(raw[pos]);
            let num_jumps = pos.saturating_sub(1) / 256;
            if pos > num_jumps + row_var_cols {
                let table_end = pos - num_jumps;
                var_offsets.reserve(row_var_cols + 1);
                for k in 0..=row_var_cols {
                    var_offsets.push(usize::from(raw[table_end - 1 - k]));
                }
                for j in 0..num_jumps {
                    let jump_col = usize::from(raw[pos - 1 - j]);
                    for off in var_offsets.iter_mut().skip(jump_col) {
                        *off += 256;
                    }
                }
            }
        }
        Some((row_cols, 1, null_mask, var_offsets))
    }

    fn crack_row_jet4<'r>(&self, tdef: &TableDef, raw: &'r [u8]) -> Option<(usize, usize, &'r [u8], Vec<usize>)> {
        let row_cols = usize::from(u16_le(raw, 0)?);
        let null_len = row_cols.div_ceil(8);
        if raw.len() < 2 + null_len {
            return None;
        }
        let null_start = raw.len() - null_len;
        let null_mask = &raw[null_start..];
        let mut var_offsets = Vec::new();
        if tdef.num_var_cols > 0 && null_start >= 4 {
            let pos = null_start - 2;
            let row_var_cols = usize::from(u16_le(raw, pos)?);
            let needed = (row_var_cols + 1).checked_mul(2)?;
            if pos >= needed {
                var_offsets.reserve(row_var_cols + 1);
                for k in 0..=row_var_cols {
                    let off = usize::from(u16_le(raw, pos - 2 * (k + 1))?);
                    var_offsets.push(off);
                }
            }
        }
        Some((row_cols, 2, null_mask, var_offsets))
    }

    fn decode_field(&self, col: &ColumnDef, data: &[u8]) -> String {
        match col.col_type {
            0x02 => data.first().map_or_else(String::new, |v| v.to_string()),
            0x03 => i16_le(data, 0).map_or_else(String::new, |v| v.to_string()),
            0x04 | 0x12 => i32_le(data, 0).map_or_else(String::new, |v| v.to_string()),
            0x05 => i64_le(data, 0).map_or_else(String::new, format_currency),
            0x06 => f32_le(data, 0).map_or_else(String::new, |v| format!("{v}")),
            0x07 => f64_le(data, 0).map_or_else(String::new, |v| format!("{v}")),
            0x08 => f64_le(data, 0).map_or_else(String::new, format_access_datetime),
            0x0A => self.decode_text(data),
            0x0C => self.decode_memo(data),
            0x0F => format_guid(data),
            0x10 => format_numeric(data, col.scale),
            0x13 | 0x14 => i64_le(data, 0).map_or_else(String::new, |v| v.to_string()),
            _ => String::new(),
        }
    }

    fn decode_text(&self, data: &[u8]) -> String {
        if self.fmt.is_jet3() { decode_win1252(data) } else { decode_jet4_text(data) }
    }

    fn decode_memo(&self, data: &[u8]) -> String {
        if data.len() < 12 {
            return self.decode_text(data);
        }
        let len_flags = u32_le(data, 0).unwrap_or(0);
        let total_len = usize::try_from(len_flags & 0x3FFF_FFFF).unwrap_or(0);
        if (len_flags & 0x8000_0000) != 0 {
            let end = 12usize.saturating_add(total_len).min(data.len());
            return self.decode_text(&data[12..end]);
        }
        let ptr = u32_le(data, 4).unwrap_or(0);
        let mut cur_row = usize::try_from(ptr & 0xFF).unwrap_or(0);
        let mut cur_page = ptr >> 8;
        if cur_page == 0 {
            return String::new();
        }
        if (len_flags & 0x4000_0000) != 0 {
            let Some(chunk) = self.read_page_row_slice(cur_page, cur_row) else {
                return String::new();
            };
            let end = total_len.min(chunk.len());
            return self.decode_text(&chunk[..end]);
        }
        let mut collected = Vec::with_capacity(total_len.min(1 << 20));
        let mut seen = BTreeSet::new();
        for _ in 0..MAX_LVAL_HOPS {
            if cur_page == 0 || !seen.insert((cur_page, cur_row)) || collected.len() >= total_len {
                break;
            }
            let Some(chunk) = self.read_page_row_slice(cur_page, cur_row) else { break };
            if chunk.len() < 4 {
                break;
            }
            let next_ptr = u32_le(chunk, 0).unwrap_or(0);
            collected.extend_from_slice(&chunk[4..]);
            cur_row = usize::try_from(next_ptr & 0xFF).unwrap_or(0);
            cur_page = next_ptr >> 8;
        }
        collected.truncate(total_len);
        self.decode_text(&collected)
    }

    fn catalog(&self) -> Result<Vec<CatalogEntry>, AccessError> {
        let msys = self.read_tdef(MSYS_OBJECTS_PAGE)?;
        let idx_id = msys.columns.iter().position(|c| c.name.eq_ignore_ascii_case("Id"));
        let idx_name = msys.columns.iter().position(|c| c.name.eq_ignore_ascii_case("Name"));
        let idx_type = msys.columns.iter().position(|c| c.name.eq_ignore_ascii_case("Type"));
        let idx_flags = msys.columns.iter().position(|c| c.name.eq_ignore_ascii_case("Flags"));

        let (Some(i_id), Some(i_name), Some(i_type)) = (idx_id, idx_name, idx_type) else {
            return Err(AccessError::Invalid("The Access database MSysObjects catalog is missing required Id, Name, or Type columns.".to_owned()));
        };

        let mut entries = Vec::new();
        for row in self.read_table_rows(&msys, usize::MAX) {
            let name = row.get(i_name).map(|s| s.trim().to_owned()).unwrap_or_default();
            if name.is_empty() {
                continue;
            }
            let id = row.get(i_id).and_then(|s| s.parse::<i32>().ok()).unwrap_or(0);
            let obj_type = row.get(i_type).and_then(|s| s.parse::<i16>().ok()).unwrap_or(0);
            let flags = idx_flags.and_then(|i| row.get(i)).and_then(|s| s.parse::<i32>().ok()).unwrap_or(0);

            if is_hidden_system_object(&name, flags) {
                continue;
            }
            if let Ok(tdef_page) = u32::try_from(id)
                && tdef_page >= 2
            {
                entries.push(CatalogEntry { name, tdef_page, obj_type });
            }
        }
        Ok(entries)
    }
}

fn is_hidden_system_object(name: &str, flags: i32) -> bool {
    let uflags = flags as u32;
    name.starts_with("MSys") || name.starts_with("~") || (uflags & 0x8000_0002) != 0
}

/// Lists user tables stored in an Access database byte buffer, excluding `MSys*` system tables.
pub fn list_tables(bytes: &[u8]) -> Result<Vec<String>, String> {
    list_tables_inner(bytes).map_err(AccessError::into_message)
}

fn list_tables_inner(bytes: &[u8]) -> Result<Vec<String>, AccessError> {
    let db = Db::open(bytes)?;
    let entries = db.catalog()?;
    Ok(entries.into_iter().filter(|e| e.obj_type == 1).map(|e| e.name).collect())
}

/// Lists user tables in an Access `.mdb` or `.accdb` file on disk.
///
/// On Windows, falls back to the Microsoft Access Database Engine ODBC driver if the file
/// uses an unsupported Access variant.
pub fn list_tables_path(path: &Path) -> Result<Vec<String>, String> {
    let bytes = crate::import::read_capped(path)?;
    match list_tables_inner(&bytes) {
        Ok(tables) => Ok(tables),
        Err(AccessError::UnsupportedVariant(reason)) => fallback_list_tables(path, &reason),
        Err(e) => Err(e.into_message()),
    }
}

/// Reads a table (or the first user table when `table_name` is `None`) from Access bytes.
pub fn read_table(bytes: &[u8], table_name: Option<&str>) -> Result<AccessTable, String> {
    read_table_inner(bytes, table_name).map_err(AccessError::into_message)
}

fn read_table_inner(bytes: &[u8], table_name: Option<&str>) -> Result<AccessTable, AccessError> {
    let db = Db::open(bytes)?;
    let entries = db.catalog()?;
    let local_tables: Vec<&CatalogEntry> = entries.iter().filter(|e| e.obj_type == 1).collect();

    let chosen = match table_name {
        Some(wanted) => {
            if let Some(local) = local_tables.iter().find(|e| e.name.eq_ignore_ascii_case(wanted)) {
                *local
            } else if let Some(linked) = entries.iter().find(|e| e.name.eq_ignore_ascii_case(wanted) && matches!(e.obj_type, 4 | 6)) {
                return Err(AccessError::UnsupportedVariant(format!(
                    "Table '{0}' is a linked external table (type {1}), which cannot be read from standalone database bytes.",
                    linked.name, linked.obj_type
                )));
            } else {
                let available: Vec<&str> = local_tables.iter().map(|e| e.name.as_str()).collect();
                let hint = if available.is_empty() {
                    "No user tables were found in this database.".to_owned()
                } else {
                    format!("Available tables: {}.", available.join(", "))
                };
                return Err(AccessError::MissingTable(format!("Table '{wanted}' was not found in the Access database. {hint}")));
            }
        }
        None => local_tables.first().copied().ok_or_else(|| AccessError::MissingTable("The Access database contains no user tables.".to_owned()))?,
    };

    let tdef = db.read_tdef(chosen.tdef_page)?;
    if tdef.columns.is_empty() {
        return Err(AccessError::Invalid(format!("Table '{}' has no columns.", chosen.name)));
    }
    let columns = tdef.columns.iter().map(|c| c.name.clone()).collect();
    let max_rows = crate::merge::MAX_RECIPIENTS;
    let rows = db.read_table_rows(&tdef, max_rows);
    Ok(AccessTable { name: chosen.name.clone(), columns, rows })
}

/// Reads a table (or the first user table when `table_name` is `None`) from an Access `.mdb` or `.accdb` file.
///
/// On Windows, falls back to the Microsoft Access Database Engine ODBC driver if the file
/// uses an unsupported Access variant.
pub fn read_path(path: &Path, table_name: Option<&str>) -> Result<AccessTable, String> {
    let bytes = crate::import::read_capped(path)?;
    match read_table_inner(&bytes, table_name) {
        Ok(table) => Ok(table),
        Err(AccessError::UnsupportedVariant(reason)) => fallback_read_table(path, table_name, &reason),
        Err(e) => Err(e.into_message()),
    }
}

#[cfg(not(target_os = "windows"))]
fn fallback_list_tables(_path: &Path, reason: &str) -> Result<Vec<String>, String> {
    Err(format!("{reason} Reading this variant directly requires the Microsoft Access Database Engine ODBC driver on Windows."))
}

#[cfg(not(target_os = "windows"))]
fn fallback_read_table(_path: &Path, _table_name: Option<&str>, reason: &str) -> Result<AccessTable, String> {
    Err(format!("{reason} Reading this variant directly requires the Microsoft Access Database Engine ODBC driver on Windows."))
}

#[cfg(target_os = "windows")]
fn find_windows_odbc_driver() -> Option<String> {
    let output = std::process::Command::new("reg.exe").args(["query", r"HKLM\SOFTWARE\ODBC\ODBCINST.INI\ODBC Drivers"]).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    for candidate in ["Microsoft Access Driver (*.mdb, *.accdb)", "Microsoft Access Driver (*.mdb)"] {
        if stdout.contains(candidate) {
            return Some(candidate.to_owned());
        }
    }
    None
}

#[cfg(target_os = "windows")]
fn missing_driver_error(reason: &str) -> String {
    format!("{reason} The Microsoft Access Database Engine ODBC driver ('Microsoft Access Driver (*.mdb, *.accdb)') is not installed on this system.")
}

#[cfg(target_os = "windows")]
fn ps_escape(s: &str) -> String {
    s.replace('\'', "''")
}

#[cfg(target_os = "windows")]
fn fallback_list_tables(path: &Path, reason: &str) -> Result<Vec<String>, String> {
    let Some(driver) = find_windows_odbc_driver() else {
        return Err(missing_driver_error(reason));
    };
    let abs = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let conn = format!("Driver={{{driver}}};Dbq={};", abs.to_string_lossy());
    let script = format!(
        "$c = New-Object System.Data.Odbc.OdbcConnection('{}'); $c.Open(); try {{ $t = $c.GetSchema('Tables'); $t.Rows | Where-Object {{ $_.TABLE_TYPE -eq 'TABLE' }} | ForEach-Object {{ $_.TABLE_NAME }} }} finally {{ $c.Close() }}",
        ps_escape(&conn)
    );
    let out = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .output()
        .map_err(|e| format!("{reason} Failed to query ODBC driver '{driver}': {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_owned();
        return Err(format!("{reason} ODBC driver '{driver}' could not open the database: {stderr}"));
    }
    let tables: Vec<String> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with("MSys") && !l.starts_with('~'))
        .map(str::to_owned)
        .collect();
    Ok(tables)
}

#[cfg(target_os = "windows")]
fn fallback_read_table(path: &Path, table_name: Option<&str>, reason: &str) -> Result<AccessTable, String> {
    let tables = fallback_list_tables(path, reason)?;
    let chosen = match table_name {
        Some(wanted) => tables
            .iter()
            .find(|t| t.eq_ignore_ascii_case(wanted))
            .cloned()
            .ok_or_else(|| format!("Table '{wanted}' was not found in the Access database."))?,
        None => tables.into_iter().next().ok_or_else(|| "The Access database contains no user tables.".to_owned())?,
    };
    let Some(driver) = find_windows_odbc_driver() else {
        return Err(missing_driver_error(reason));
    };
    let abs = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let conn = format!("Driver={{{driver}}};Dbq={};", abs.to_string_lossy());
    let bracketed = chosen.replace(']', "]]");
    let script = format!(
        "$c = New-Object System.Data.Odbc.OdbcConnection('{}'); $c.Open(); try {{ $cmd = $c.CreateCommand(); $cmd.CommandText = 'SELECT * FROM [{}]'; $r = $cmd.ExecuteReader(); $cols = @(); for ($i=0; $i -lt $r.FieldCount; $i++) {{ $cols += $r.GetName($i) }}; $rows = @(); while ($r.Read()) {{ $row = @(); for ($i=0; $i -lt $r.FieldCount; $i++) {{ if ($r.IsDBNull($i)) {{ $row += '' }} else {{ $row += $r.GetValue($i).ToString() }} }}; $rows += ,$row }}; @{{ columns = $cols; rows = $rows }} | ConvertTo-Json -Compress -Depth 4 }} finally {{ $c.Close() }}",
        ps_escape(&conn),
        ps_escape(&bracketed)
    );
    let out = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .output()
        .map_err(|e| format!("{reason} Failed to read via ODBC driver '{driver}': {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_owned();
        return Err(format!("{reason} ODBC driver '{driver}' failed reading table '{chosen}': {stderr}"));
    }
    #[derive(serde::Deserialize)]
    struct OdbcResult {
        #[serde(default)]
        columns: Vec<String>,
        #[serde(default)]
        rows: Vec<Vec<String>>,
    }
    let parsed: OdbcResult = serde_json::from_slice(&out.stdout).map_err(|e| format!("Failed to decode ODBC table output for '{chosen}': {e}"))?;
    Ok(AccessTable { name: chosen, columns: parsed.columns, rows: parsed.rows })
}

// ---------------------------------------------------------------------------------------------
// Low-level binary decoding helpers
// ---------------------------------------------------------------------------------------------

fn u16_le(b: &[u8], off: usize) -> Option<u16> {
    let s = b.get(off..off + 2)?;
    Some(u16::from_le_bytes([s[0], s[1]]))
}

fn u32_le(b: &[u8], off: usize) -> Option<u32> {
    let s = b.get(off..off + 4)?;
    Some(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn i16_le(b: &[u8], off: usize) -> Option<i16> {
    let s = b.get(off..off + 2)?;
    Some(i16::from_le_bytes([s[0], s[1]]))
}

fn i32_le(b: &[u8], off: usize) -> Option<i32> {
    let s = b.get(off..off + 4)?;
    Some(i32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn i64_le(b: &[u8], off: usize) -> Option<i64> {
    let s = b.get(off..off + 8)?;
    Some(i64::from_le_bytes([s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7]]))
}

fn f32_le(b: &[u8], off: usize) -> Option<f32> {
    let s = b.get(off..off + 4)?;
    Some(f32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn f64_le(b: &[u8], off: usize) -> Option<f64> {
    let s = b.get(off..off + 8)?;
    Some(f64::from_le_bytes([s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7]]))
}

fn decode_win1252(bytes: &[u8]) -> String {
    const HIGH: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—',
        '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
    ];
    bytes.iter().map(|&b| if (0x80..0xA0).contains(&b) { HIGH[usize::from(b - 0x80)] } else { char::from(b) }).collect()
}

fn decode_utf16le(bytes: &[u8]) -> String {
    let units = bytes.as_chunks::<2>().0.iter().copied().map(u16::from_le_bytes);
    char::decode_utf16(units).map(|r| r.unwrap_or('\u{FFFD}')).collect()
}

fn decode_jet4_text(bytes: &[u8]) -> String {
    if bytes.len() >= 2 && bytes[0] == 0xFF && bytes[1] == 0xFE {
        let mut units = Vec::with_capacity(bytes.len() - 2);
        let mut compressed = true;
        let mut i = 2;
        while i < bytes.len() {
            let b = bytes[i];
            if b == 0 {
                compressed = !compressed;
                i += 1;
            } else if compressed {
                units.push(u16::from(b));
                i += 1;
            } else if i + 1 < bytes.len() {
                units.push(u16::from_le_bytes([b, bytes[i + 1]]));
                i += 2;
            } else {
                break;
            }
        }
        char::decode_utf16(units).map(|r| r.unwrap_or('\u{FFFD}')).collect()
    } else {
        decode_utf16le(bytes)
    }
}

fn format_currency(raw: i64) -> String {
    let sign = if raw < 0 { "-" } else { "" };
    let abs = raw.unsigned_abs();
    let whole = abs / 10_000;
    let frac = abs % 10_000;
    if frac == 0 {
        format!("{sign}{whole}")
    } else {
        let frac_str = format!("{frac:04}");
        let trimmed = frac_str.trim_end_matches('0');
        format!("{sign}{whole}.{trimmed}")
    }
}

fn format_access_datetime(serial: f64) -> String {
    if !serial.is_finite() {
        return String::new();
    }
    let Some(base) = NaiveDate::from_ymd_opt(1899, 12, 30) else {
        return format!("{serial}");
    };
    let days = serial.trunc() as i64;
    let frac = serial.fract().abs();
    let Some(date) = base.checked_add_signed(Duration::days(days)) else {
        return format!("{serial}");
    };
    let secs = (frac * 86_400.0).round() as u32;
    if secs == 0 {
        date.format("%Y-%m-%d").to_string()
    } else {
        let time = NaiveTime::from_num_seconds_from_midnight_opt(secs.min(86_399), 0).unwrap_or_default();
        format!("{} {}", date.format("%Y-%m-%d"), time.format("%H:%M:%S"))
    }
}

fn format_guid(b: &[u8]) -> String {
    if b.len() < 16 {
        return String::new();
    }
    let d1 = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
    let d2 = u16::from_le_bytes([b[4], b[5]]);
    let d3 = u16::from_le_bytes([b[6], b[7]]);
    format!("{{{d1:08x}-{d2:04x}-{d3:04x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}}}", b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15])
}

fn format_numeric(b: &[u8], scale: u8) -> String {
    if b.len() < 17 {
        return String::new();
    }
    let neg = (b[0] & 0x80) != 0;
    let mut val = 0u128;
    for &chunk in b[1..17].as_chunks::<4>().0 {
        val = (val << 32) | u128::from(u32::from_be_bytes(chunk));
    }
    let s = val.to_string();
    let scale = usize::from(scale);
    let body = if scale == 0 {
        s
    } else if s.len() <= scale {
        format!("0.{}{s}", "0".repeat(scale - s.len()))
    } else {
        let split = s.len() - scale;
        format!("{}.{}", &s[..split], &s[split..])
    };
    if neg && val != 0 { format!("-{body}") } else { body }
}
