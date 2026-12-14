//! Bringing in text from Word, RTF and plain text files, and recipient lists from CSV, Excel
//! and vCard files.

use std::path::Path;

use craft_wordmodel as word;

use crate::model::*;

/// Text brought in, with its formatting and the pictures in it.
#[derive(Clone, Debug, Default)]
pub struct Story {
    pub text: String,
    pub rich: RichText,
    /// The font size most of the text has, and its font.
    pub size: Option<f32>,
    pub font: Option<String>,
}

impl Story {
    pub fn plain(text: &str) -> Self {
        let text = text.replace("\r\n", "\n").replace(['\r', '\u{c}'], "\n");
        Self { text: text.trim_start_matches('\u{feff}').to_owned(), ..Default::default() }
    }

    /// The whole story in a text box like `tb`, in place of what it holds.
    pub fn fill(&self, tb: &mut TextBoxData) {
        tb.text.clone_from(&self.text);
        tb.rich.spans.clone_from(&self.rich.spans);
        tb.rich.paras.clone_from(&self.rich.paras);
        if let Some(s) = self.size {
            tb.font_size = s;
        }
        if let Some(f) = &self.font {
            tb.font_family.clone_from(f);
        }
    }
}

const MAX_TEXT_FILE: u64 = 512 << 20;

pub const TEXT_EXTENSIONS: [&str; 8] = ["docx", "docm", "dotx", "doc", "dot", "rtf", "txt", "md"];
pub const LIST_EXTENSIONS: [&str; 7] = ["csv", "tsv", "txt", "xlsx", "xlsm", "xls", "vcf"];

pub fn read_capped(path: &Path) -> Result<Vec<u8>, String> {
    let size = std::fs::metadata(path).map_err(|e| format!("The file could not be opened: {e}"))?.len();
    if size > MAX_TEXT_FILE {
        return Err("The file is too large.".to_owned());
    }
    std::fs::read(path).map_err(|e| format!("The file could not be read: {e}"))
}

/// Insert Text File: what a Word, RTF or text file holds.
pub fn story_from_bytes(bytes: &[u8]) -> Result<Story, String> {
    if bytes.starts_with(b"PK\x03\x04") {
        let doc = craft_docx::read_with_password(bytes, None).map_err(|e| format!("The Word document could not be read: {e}"))?;
        return Ok(story_from_word(&doc));
    }
    if bytes.starts_with(b"{\\rtf") {
        let doc = craft_rtf::doc::import(bytes).map_err(|e| format!("The RTF file could not be read: {e}"))?;
        return Ok(story_from_word(&doc));
    }
    if bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]) {
        let doc = craft_doc_binary::read(bytes).map_err(|e| format!("The Word document could not be read: {e}"))?;
        return Ok(story_from_word(&doc));
    }
    Ok(Story::plain(&decode_text(bytes)?))
}

/// Text in UTF-8, UTF-16 with a byte order mark, or Windows Latin.
pub fn decode_text(bytes: &[u8]) -> Result<String, String> {
    let wide = |le: bool| {
        let units = bytes[2..].as_chunks().0.iter().map(|c| if le { u16::from_le_bytes(*c) } else { u16::from_be_bytes(*c) });
        char::decode_utf16(units).map(|c| c.unwrap_or('\u{fffd}')).collect::<String>()
    };
    match bytes {
        [0xff, 0xfe, ..] => return Ok(wide(true)),
        [0xfe, 0xff, ..] => return Ok(wide(false)),
        _ => {}
    }
    if let Ok(s) = std::str::from_utf8(bytes) {
        return Ok(s.trim_start_matches('\u{feff}').to_owned());
    }
    if bytes.contains(&0) {
        return Err("This is not a text file.".to_owned());
    }
    const HIGH: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—',
        '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
    ];
    Ok(bytes.iter().map(|b| if (0x80..0xa0).contains(b) { HIGH[usize::from(*b - 0x80)] } else { char::from(*b) }).collect())
}

pub fn story_from_word(doc: &word::Document) -> Story {
    let mut w = Walk { doc, out: Story::default(), count: 0, formats: Vec::new() };
    w.blocks(&doc.body, 0);
    let Walk { mut out, formats, .. } = w;
    if out.text.ends_with('\n') {
        out.text.pop();
    }
    // What most of the text has becomes the box's own, so its spans hold only the differences.
    let common = |key: &dyn Fn(&CharPatch) -> Option<String>| {
        let mut n: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
        for (r, p) in &formats {
            if let Some(k) = key(p) {
                *n.entry(k).or_default() += r.len();
            }
        }
        n.into_iter().max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(&a.0))).map(|x| x.0)
    };
    out.font = common(&|p| p.font.clone());
    out.size = common(&|p| p.size.map(|s| s.to_string())).and_then(|s| s.parse().ok());
    for (r, mut p) in formats {
        if p.font == out.font {
            p.font = None;
        }
        if p.size == out.size {
            p.size = None;
        }
        let end = r.end.min(out.text.len());
        if !p.is_empty() && r.start < end {
            out.rich.format(r.start..end, &p);
        }
    }
    out
}

struct Walk<'a> {
    doc: &'a word::Document,
    out: Story,
    /// Paragraphs so far.
    count: usize,
    formats: Vec<(std::ops::Range<usize>, CharPatch)>,
}

impl Walk<'_> {
    fn blocks(&mut self, blocks: &word::Blocks, depth: usize) {
        if depth > 16 {
            return;
        }
        for b in blocks.iter() {
            match &**b {
                word::Block::Para(p) => self.para(p),
                // A row to a line, its cells apart by tabs.
                word::Block::Table(t) => {
                    for row in &t.rows {
                        let cells: Vec<String> = row.cells.iter().map(|c| cell_text(&c.blocks, depth + 1)).collect();
                        self.out.text.push_str(&cells.join("\t"));
                        self.end_para(ParaPatch::default());
                    }
                }
            }
        }
    }

    fn end_para(&mut self, patch: ParaPatch) {
        self.out.text.push('\n');
        if patch != ParaPatch::default() {
            self.out.rich.format_paras(self.count..self.count + 1, &patch);
        }
        self.count += 1;
    }

    fn para(&mut self, p: &word::Paragraph) {
        let st = self.doc.styles.resolve_para(&p.props);
        let style = p.props.style.as_deref();
        let mut patch = ParaPatch {
            align: Some(match st.align {
                word::Align::Left => TextAlign::Left,
                word::Align::Center => TextAlign::Center,
                word::Align::Right => TextAlign::Right,
                word::Align::Justify | word::Align::Distribute => TextAlign::Justify,
            }),
            ..Default::default()
        };
        if patch.align == Some(TextAlign::Left) {
            patch.align = None;
        }
        let set = |v: f32| (v.abs() > 0.05).then_some(v);
        (patch.space_before, patch.space_after) = (set(st.space_before), set(st.space_after));
        (patch.indent_left, patch.indent_right, patch.first_line) = (set(st.indent_left), set(st.indent_right), set(st.indent_first));
        if let word::props::LineSpacing::Multiple(m) = st.line_spacing
            && (m - 1.0).abs() > 0.01
        {
            patch.line_spacing = Some(m * 1.2);
        }
        let tabs: Vec<TabStop> = st.tabs.iter().map(tab_stop).collect();
        patch.tabs = (!tabs.is_empty()).then(|| TabStop::tidy(&tabs));
        if let Some(n) = st.numbering
            && let Some(level) = self.doc.numbering.level(n.num, n.level)
        {
            use word::section::NumFormat as F;
            patch.level = Some(n.level.min(8));
            patch.list = Some(match level.format {
                F::Bullet | F::None => {
                    let sign = level.text.chars().next().unwrap_or('\u{2022}');
                    let font = level.chr.font.as_deref().unwrap_or_default();
                    ListKind::Bullet(BulletStyle::of_char(craft_math::symbol_fonts::symbol_char(font, sign).unwrap_or(sign)))
                }
                F::UpperRoman => ListKind::Number(NumberStyle::UpperRoman),
                F::LowerRoman => ListKind::Number(NumberStyle::LowerRoman),
                F::UpperLetter => ListKind::Number(NumberStyle::UpperAlpha),
                F::LowerLetter => ListKind::Number(NumberStyle::LowerAlpha),
                F::DecimalZero => ListKind::Number(NumberStyle::LeadingZero),
                F::Ordinal => ListKind::Number(NumberStyle::Ordinal),
                F::CardinalText => ListKind::Number(NumberStyle::Words),
                F::OrdinalText => ListKind::Number(NumberStyle::OrdinalWords),
                _ => ListKind::Number(NumberStyle::Decimal),
            });
            if !matches!(level.format, F::Bullet | F::None) {
                let (open, close) = (level.text.split('%').next().unwrap_or_default(), level.text.trim_start_matches(|c: char| !c.is_ascii_digit()));
                patch.number_end = match (open.trim(), close.trim_start_matches(|c: char| c.is_ascii_digit()).trim()) {
                    ("", "") => Some(NumberEnd::Plain),
                    ("", ")") => Some(NumberEnd::Paren),
                    ("(", ")") => Some(NumberEnd::Parens),
                    ("", ":") => Some(NumberEnd::Colon),
                    ("", "]") => Some(NumberEnd::Square),
                    ("[", "]") => Some(NumberEnd::DoubleSquare),
                    ("-", "-") => Some(NumberEnd::Hyphens),
                    _ => None,
                };
            }
            // The list brings its own hanging indent.
            (patch.indent_left, patch.first_line) = (None, None);
        }
        (patch.keep_next, patch.keep_lines) = (st.keep_next.then_some(true), st.keep_lines.then_some(true));
        let mut at = 0;
        let mut object = 0;
        for r in &p.runs {
            let Some(piece) = p.text.get(at..at + r.len) else { break };
            at += r.len;
            let rc = self.doc.styles.resolve_char(style, &r.props);
            let mut start = self.out.text.len();
            for c in piece.chars() {
                match c {
                    word::para::OBJ => {
                        if let Some(o) = p.objects.get(object) {
                            self.object(o);
                        }
                        start = self.out.text.len();
                        object += 1;
                    }
                    _ if rc.hidden || rc.del.is_some() => {}
                    // A line break inside a paragraph stays inside it.
                    '\n' => self.out.text.push('\u{2028}'),
                    word::para::PAGE_BREAK | word::para::COLUMN_BREAK => {}
                    c => self.out.text.push(c),
                }
            }
            let end = self.out.text.len();
            if end > start {
                self.formats.push((start..end, char_patch(&rc)));
            }
        }
        self.end_para(patch);
    }

    fn object(&mut self, o: &word::InlineObject) {
        match o {
            word::InlineObject::Image { media, w, h, alt, float, crop, .. } => {
                let Some(b) = self.doc.media.get(media).filter(|b| crate::picture::decode(b).is_ok()) else { return };
                // Not wider than a page of letter paper leaves room for.
                let size = [*w, *h].map(|v| if v.is_finite() { v.clamp(4.0, 5000.0) } else { 72.0 });
                let k = (468.0 / size[0]).min(1.0);
                let data = PictureData {
                    image_png: Some(ImageBytes::new(b.to_vec())),
                    edit: PictureEdit { crop: crop.map(|c| if c.is_finite() { c.clamp(0.0, 0.95) } else { 0.0 }), ..Default::default() },
                    ..PictureData::empty()
                };
                let mut o = crate::gallery::object([0.0, 0.0, size[0] * k, size[1] * k], "Picture", PubObjectKind::Picture(data));
                o.props.alt_text.clone_from(alt);
                let place = match (float.wrap, float.h_align) {
                    (word::para::Wrap::Inline | word::para::Wrap::TopAndBottom, _) => InlinePlace::Line,
                    (_, Some(word::para::FloatAlign::End)) => InlinePlace::Right,
                    _ => InlinePlace::Left,
                };
                let at = self.out.text.len();
                self.out.text.push(OBJECT);
                self.formats.push((at..self.out.text.len(), CharPatch { object: Some(Inline::new(place, o)), ..Default::default() }));
            }
            word::InlineObject::Field { result, .. } => self.out.text.push_str(&result.replace('\n', " ")),
            _ => {}
        }
    }
}

fn cell_text(blocks: &word::Blocks, depth: usize) -> String {
    if depth > 16 {
        return String::new();
    }
    let mut out = Vec::new();
    for b in blocks.iter() {
        match &**b {
            word::Block::Para(p) => out.push(p.text.replace(['\n', '\t', word::para::OBJ], " ")),
            word::Block::Table(t) => out.extend(t.rows.iter().flat_map(|r| &r.cells).map(|c| cell_text(&c.blocks, depth + 1))),
        }
    }
    out.join(" ").trim().to_owned()
}

fn char_patch(c: &word::resolve::ResolvedChar) -> CharPatch {
    use word::props::{TextColor, Underline, VertAlign};
    let on = |b: bool| b.then_some(true);
    CharPatch {
        font: Some(c.font.clone()),
        size: Some(c.size),
        bold: on(c.bold),
        italic: on(c.italic),
        underline: on(c.underline != Default::default()),
        strike: on(c.strike || c.double_strike),
        color: match c.color {
            TextColor::Rgb(rgb) => Some([rgb.0, rgb.1, rgb.2, 255]).filter(|c| *c != [0, 0, 0, 255]),
            TextColor::Auto => None,
        },
        highlight: c.highlight.map(|h| [h.0, h.1, h.2, 255]),
        baseline: match c.vert_align {
            VertAlign::Baseline => None,
            VertAlign::Superscript => Some(Baseline::Superscript),
            VertAlign::Subscript => Some(Baseline::Subscript),
        },
        caps: if c.caps {
            Some(Caps::AllCaps)
        } else if c.small_caps {
            Some(Caps::SmallCaps)
        } else {
            None
        },
        tracking: (c.spacing.abs() > 0.01).then_some(c.spacing),
        scale: ((c.scale - 100.0).abs() > 0.5).then_some(c.scale / 100.0),
        effect: if c.emboss {
            Some(TextEffect::Emboss)
        } else if c.engrave {
            Some(TextEffect::Engrave)
        } else if c.outline {
            Some(TextEffect::Outline)
        } else {
            c.shadow.then_some(TextEffect::Shadow)
        },
        link: c.link.as_ref().map(|l| l.to_string()).filter(|l| !l.is_empty()),
        underline_style: match c.underline {
            Underline::None | Underline::Single => None,
            Underline::Words => Some(UnderlineStyle::Words),
            Underline::Double => Some(UnderlineStyle::Double),
            Underline::Thick => Some(UnderlineStyle::Thick),
            Underline::Dotted => Some(UnderlineStyle::Dotted),
            Underline::Dash => Some(UnderlineStyle::Dash),
            Underline::DotDash => Some(UnderlineStyle::DotDash),
            Underline::DotDotDash => Some(UnderlineStyle::DotDotDash),
            Underline::Wave => Some(UnderlineStyle::Wavy),
            Underline::DoubleWave => Some(UnderlineStyle::WavyDouble),
        },
        ligatures: c.ligatures.map(|l| match (l.standard, l.discretional, l.historical) {
            (_, true, true) => Ligatures::All,
            (_, true, _) => Ligatures::Discretionary,
            (_, _, true) => Ligatures::Historical,
            (true, ..) => Ligatures::Standard,
            _ => Ligatures::None,
        }),
        lang: c.lang.as_ref().map(|l| l.to_string()).filter(|l| !l.is_empty() && !l.starts_with("en")),
        ..Default::default()
    }
}

// ---------------------------------------------------------------------------------------------
// Recipient lists and spreadsheets
// ---------------------------------------------------------------------------------------------

/// The records of a CSV, tab-separated or Excel file, its first row included.
pub fn records_from_bytes(bytes: &[u8]) -> Result<Vec<Vec<String>>, String> {
    let max_rows = crate::merge::MAX_RECIPIENTS + 1;
    let max_cols = crate::merge::MAX_FIELDS;
    if bytes.starts_with(b"PK\x03\x04") {
        return workbook_records(bytes, max_rows, max_cols);
    }
    if bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]) {
        return old_workbook_records(bytes, max_rows, max_cols);
    }
    let text = decode_text(bytes)?;
    let delim = char::from(craft_csv::sniff_csv_delimiter(&text, '"'));
    let mut rows = craft_csv::records(&text, delim, '"', max_rows, max_cols);
    rows.retain(|r| r.iter().any(|c| !c.trim().is_empty()));
    if rows.is_empty() { Err("The file has no records.".to_owned()) } else { Ok(rows) }
}

/// The recipients in a local list, with a header row for the merge fields.
pub fn read_recipient_list(path: &Path) -> Result<Vec<Vec<String>>, String> {
    let bytes = read_capped(path)?;
    if !path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("vcf")) {
        return records_from_bytes(&bytes);
    }

    let columns = [
        "First Name",
        "Last Name",
        "Full Name",
        "Email",
        "Phone",
        "Organization",
        "Job Title",
        "Street Address",
        "City",
        "State",
        "ZIP Code",
        "Country",
    ];
    let mut rows = vec![columns.map(str::to_owned).to_vec()];
    for contact in craft_vcard::parse_bytes(&bytes) {
        let address = contact.addresses.into_iter().next().unwrap_or_default();
        let first_value = |values: Vec<craft_vcard::Labeled>| values.into_iter().next().map(|v| v.value).unwrap_or_default();
        let row = [
            contact.first,
            contact.last,
            contact.display_name,
            first_value(contact.emails),
            first_value(contact.phones),
            contact.company,
            contact.title,
            address.street,
            address.city,
            address.region,
            address.postal_code,
            address.country,
        ];
        if row.iter().any(|v| !v.trim().is_empty()) {
            rows.push(row.into());
        }
    }
    if rows.len() == 1 { Err("The file has no records.".to_owned()) } else { Ok(rows) }
}

/// The first sheet with anything on it of an Excel 97 to 2003 workbook.
fn old_workbook_records(bytes: &[u8], max_rows: usize, max_cols: usize) -> Result<Vec<Vec<String>>, String> {
    let book = craft_xls::read(bytes).map_err(|e| format!("The workbook could not be read: {e}"))?.workbook;
    let sheet = book.sheets.iter().find(|s| !s.cells.is_empty()).ok_or("The file has no records.")?;
    let mut rows: Vec<Vec<String>> = Vec::new();
    for (at, cell) in &sheet.cells {
        let (r, c) = (at.row as usize, at.col as usize);
        if r >= max_rows || c >= max_cols {
            continue;
        }
        let format = cell.format.and_then(|f| book.formats.get(usize::from(f))).map_or("", |f| f.number_format.as_str());
        let value = match &cell.value {
            craft_xls::Value::Text(t) => craft_xlsx::Value::Text(t.to_string().into()),
            craft_xls::Value::Number(n) => craft_xlsx::Value::Number(*n),
            craft_xls::Value::Bool(b) => craft_xlsx::Value::Bool(*b),
            _ => continue,
        };
        let text = show(&value, format, book.date_1904);
        if rows.len() <= r {
            rows.resize(r + 1, Vec::new());
        }
        if rows[r].len() <= c {
            rows[r].resize(c + 1, String::new());
        }
        rows[r][c] = text;
    }
    rows.retain(|r| r.iter().any(|c| !c.trim().is_empty()));
    if rows.is_empty() { Err("The file has no records.".to_owned()) } else { Ok(rows) }
}

fn workbook_records(bytes: &[u8], max_rows: usize, max_cols: usize) -> Result<Vec<Vec<String>>, String> {
    let bad = |e: craft_xlsx::Error| format!("The workbook could not be read: {e}");
    let mut p = craft_xlsx::Package::open(bytes, &craft_xlsx::Limits::default()).map_err(bad)?;
    let wb = p.workbook().map_err(bad)?;
    let strings = p.shared_strings().map_err(bad)?;
    let styles = p.styles().map_err(bad)?;
    let date_1904 = wb.date_1904;
    for entry in &wb.sheets {
        let mut rows: Vec<Vec<String>> = Vec::new();
        let read = p.sheet(entry, |row| {
            if rows.len() < max_rows {
                let mut out: Vec<String> = Vec::new();
                for c in &row.cells {
                    let col = c.at.col as usize;
                    if col >= max_cols {
                        continue;
                    }
                    let code = styles.as_ref().and_then(|s| s.cell_number_format(c.style)).unwrap_or("General");
                    let text = show(&c.value.resolve(&strings, date_1904), code, date_1904);
                    if !text.is_empty() {
                        out.resize(out.len().max(col + 1), String::new());
                        out[col] = text;
                    }
                }
                if !out.is_empty() {
                    rows.push(out);
                }
            }
            Ok(())
        });
        // The first sheet that holds anything is the list.
        if read.is_ok() && !rows.is_empty() {
            return Ok(rows);
        }
    }
    Err("The workbook has no records.".to_owned())
}

/// A cell's value as a person would write it.
fn show(v: &craft_xlsx::Value, code: &str, date_1904: bool) -> String {
    use craft_xlsx::Value as V;
    match v {
        V::Empty | V::Error(_) => String::new(),
        V::Text(t) => t.to_string(),
        V::Bool(b) => if *b { "TRUE" } else { "FALSE" }.to_owned(),
        V::Number(n) => {
            // Letters outside quotes and brackets that only a date format has.
            let mut quoted = false;
            let mut depth = 0;
            let bare: String = code
                .chars()
                .filter(|c| {
                    match c {
                        '"' => quoted = !quoted,
                        '[' => depth += 1,
                        ']' => depth -= 1,
                        _ => {}
                    }
                    !quoted && depth == 0
                })
                .collect::<String>()
                .to_ascii_lowercase();
            let dated = bare.contains(['y', 'd']) && !bare.contains("general");
            if dated && (0.0..3_000_000.0).contains(n) {
                let base = if date_1904 { chrono::NaiveDate::from_ymd_opt(1904, 1, 1) } else { chrono::NaiveDate::from_ymd_opt(1899, 12, 30) };
                if let Some(d) = base.and_then(|b| b.checked_add_days(chrono::Days::new(*n as u64))) {
                    return d.format("%Y-%m-%d").to_string();
                }
            }
            let places = bare.split(';').next().and_then(|s| s.split_once('.')).map(|(_, f)| f.chars().take_while(|c| *c == '0').count());
            match places {
                Some(p) if p > 0 && !bare.contains(['%', 'e']) => format!("{n:.p$}"),
                _ => format!("{n}"),
            }
        }
    }
}

fn tab_stop(t: &word::props::TabStop) -> TabStop {
    use word::props::{TabAlign as A, TabLeader as L};
    TabStop {
        at: t.pos,
        align: match t.align {
            A::Center => TabAlign::Center,
            A::Right => TabAlign::Right,
            A::Decimal => TabAlign::Decimal,
            _ => TabAlign::Left,
        },
        leader: match t.leader {
            L::None => TabLeader::None,
            L::Hyphen => TabLeader::Dashes,
            L::Underscore => TabLeader::Line,
            L::Dot | L::MiddleDot => TabLeader::Dots,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_text_in_any_encoding() {
        assert_eq!(decode_text(b"caf\xc3\xa9").unwrap(), "café");
        assert_eq!(decode_text(b"\xef\xbb\xbfx").unwrap(), "x");
        assert_eq!(decode_text(b"caf\xe9 \x93hi\x94").unwrap(), "café “hi”");
        assert_eq!(decode_text(b"\xff\xfeh\0i\0").unwrap(), "hi");
        assert!(decode_text(b"\x00\x01\x80").is_err());
        assert_eq!(Story::plain("a\r\nb\rc").text, "a\nb\nc");
    }

    #[test]
    fn older_word_and_excel_files_are_read() {
        let mut d = word::Document::default();
        let bold = word::CharProps { bold: Some(true), ..Default::default() };
        d.body = std::iter::once(std::sync::Arc::new(word::Block::Para(word::Paragraph::with_text("An old letter", bold)))).collect();
        let s = story_from_bytes(&craft_doc_binary::write(&d).unwrap()).unwrap();
        assert_eq!((s.text.trim_end(), s.rich.patch_at(3).bold), ("An old letter", Some(true)));

        let cell = |s: &str| s.into();
        let rows = vec![vec![cell("Name"), cell("Number")], vec![cell("Ada"), cell("2.5")]];
        let got = records_from_bytes(&craft_xls::testing::workbook(&[("List", rows)]).unwrap()).unwrap();
        assert_eq!(got, [["Name", "Number"], ["Ada", "2.5"]]);
        assert!(story_from_bytes(&[0xD0, 0xCF, 0x11, 0xE0, 0, 1]).is_err());
    }

    #[test]
    fn rtf_keeps_its_formatting() {
        let rtf = br"{\rtf1\ansi{\fonttbl{\f0 Times New Roman;}}{\colortbl;\red255\green0\blue0;}\f0\fs24 Plain \b bold\b0  and \cf1\i red\par\qc Centred\par}";
        let s = story_from_bytes(rtf).unwrap();
        assert_eq!(s.text.trim_end(), "Plain bold and red\nCentred");
        assert_eq!((s.font.as_deref(), s.size), (Some("Times New Roman"), Some(12.0)));
        let p = s.rich.patch_at(7);
        assert_eq!((p.bold, p.font, p.size), (Some(true), None, None));
        let red = s.rich.patch_at(16);
        assert_eq!((red.color, red.italic), (Some([255, 0, 0, 255]), Some(true)));
        assert_eq!(s.rich.para(1).align, Some(TextAlign::Center));
        assert!(story_from_bytes(b"{\\rtf1 \\u999999999999? {{{{").is_ok() || story_from_bytes(b"{\\rtf1 \\u999999999999? {{{{").is_err());
    }

    #[test]
    fn word_documents_bring_lists_tables_and_styles() {
        use word::{Block, Document, Paragraph};
        let mut doc = Document::default();
        let mut styles = word::StyleSheet::builtin();
        styles.add_default_gallery();
        doc.styles = std::sync::Arc::new(styles);
        let mut h = Paragraph::with_text("Heading", Default::default());
        h.props.style = Some("Heading1".into());
        let num = std::sync::Arc::make_mut(&mut doc.numbering).add_list(word::ListKind::UpperLetter);
        let mut item = Paragraph::with_text("item", Default::default());
        item.props.numbering = Some(word::props::NumRef { num, level: 0 });
        doc.body = [h, item, Paragraph::with_text("end", Default::default())].into_iter().map(|p| std::sync::Arc::new(Block::Para(p))).collect();
        let bytes = craft_docx::write(&doc).unwrap();
        let s = story_from_bytes(&bytes).unwrap();
        assert_eq!(s.text, "Heading\nitem\nend");
        assert_eq!(s.rich.para(1).list, Some(ListKind::Number(NumberStyle::UpperAlpha)));
        assert!(s.rich.patch_at(0).size.is_some_and(|v| v > s.size.unwrap()), "a heading is larger");
    }

    #[test]
    fn lists_from_csv() {
        let r = records_from_bytes("First Name;City\r\n\"Doe; J\";Z\u{fc}rich\r\n\r\n".as_bytes()).unwrap();
        assert_eq!(r, [["First Name", "City"], ["Doe; J", "Zürich"]]);
        assert!(records_from_bytes(b"\n\n").is_err());
    }

    #[test]
    fn numbers_and_dates_read_as_written() {
        use craft_xlsx::Value as V;
        assert_eq!(show(&V::Number(45_000.0), "m/d/yyyy", false), "2023-03-15");
        assert_eq!(show(&V::Number(12.5), "0.00", false), "12.50");
        assert_eq!(show(&V::Number(90210.0), "General", false), "90210");
        assert_eq!(show(&V::Number(3.0), "\"days\" 0", false), "3");
    }

    #[test]
    fn broken_packages_are_refused() {
        assert!(story_from_bytes(b"PK\x03\x04garbage").is_err());
        assert!(records_from_bytes(b"PK\x03\x04garbage").is_err());
    }
}
