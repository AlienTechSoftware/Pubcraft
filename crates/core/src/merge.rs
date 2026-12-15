//! Mail and e-mail merge: a table of recipients with any columns, filters, sorting and the
//! `<<Field>>` codes that stand for a recipient's values.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::props::ImageBytes;

pub use crate::access::{ACCESS_EXTENSIONS, AccessFormat, AccessTable};

/// Alias for the recipient list state used across mail-merge workflows.
pub type Recipients = MailMergeState;

/// Lists user tables in an Access `.mdb` or `.accdb` byte buffer, excluding `MSys*` system tables.
pub fn list_access_tables(bytes: &[u8]) -> Result<Vec<String>, String> {
    crate::access::list_tables(bytes)
}

/// Lists user tables in an Access `.mdb` or `.accdb` file on disk, excluding `MSys*` system tables.
pub fn list_access_tables_path(path: &Path) -> Result<Vec<String>, String> {
    crate::access::list_tables_path(path)
}

/// Most recipients read from one file.
pub const MAX_RECIPIENTS: usize = 100_000;
pub const MAX_FIELDS: usize = 256;
/// Most bytes of recipients' pictures that one publication takes in.
pub const MAX_PICTURES: usize = 256 << 20;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MergeRow {
    pub values: Vec<String>,
    /// Ticked in the recipient list.
    #[serde(default = "yes")]
    pub include: bool,
}

fn yes() -> bool {
    true
}

impl MergeRow {
    pub fn new(values: Vec<String>) -> Self {
        Self { values, include: true }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "Stored")]
pub struct MailMergeState {
    pub columns: Vec<String>,
    pub rows: Vec<MergeRow>,
    /// Show a recipient's values instead of the field codes.
    pub preview: bool,
    /// The previewed row.
    pub current_index: usize,
    /// The file the recipients came from.
    pub source: Option<String>,
    /// The folder it is in, where the pictures its records name are looked for. Not kept in files:
    /// where somebody's folders are is nobody else's business.
    #[serde(skip)]
    pub folder: Option<PathBuf>,
    /// The pictures of the records, by what the record calls them.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub pictures: BTreeMap<String, ImageBytes>,
}

/// What files hold: the table above, or the fixed fields Pubcraft 0.1 wrote.
#[derive(Deserialize)]
struct Stored {
    #[serde(default)]
    columns: Vec<String>,
    #[serde(default)]
    rows: Vec<MergeRow>,
    #[serde(default)]
    recipients: Vec<OldRecipient>,
    #[serde(default)]
    preview: bool,
    #[serde(default)]
    current_index: usize,
    #[serde(default)]
    source: Option<String>,
    #[serde(default)]
    pictures: BTreeMap<String, ImageBytes>,
}

#[derive(Deserialize)]
struct OldRecipient {
    first_name: String,
    last_name: String,
    organization: String,
    address: String,
    city_state_zip: String,
    email: String,
}

impl From<Stored> for MailMergeState {
    fn from(s: Stored) -> Self {
        let old = s.columns.is_empty();
        let mut out = Self {
            columns: if old { standard_columns() } else { s.columns },
            rows: s.rows,
            preview: s.preview,
            current_index: s.current_index,
            source: s.source,
            folder: None,
            pictures: s.pictures,
        };
        if old {
            out.rows.extend(
                s.recipients
                    .into_iter()
                    .map(|r| MergeRow::new(vec![r.first_name, r.last_name, r.organization, r.address, r.city_state_zip, r.email])),
            );
        }
        out.square();
        out
    }
}

pub fn standard_columns() -> Vec<String> {
    ["First Name", "Last Name", "Organization", "Street Address", "City, State ZIP", "Email"].map(str::to_owned).to_vec()
}

impl Default for MailMergeState {
    fn default() -> Self {
        let row = |v: [&str; 6]| MergeRow::new(v.map(str::to_owned).to_vec());
        Self {
            columns: standard_columns(),
            rows: vec![
                row(["Jordan", "Ellis", "Riverbend Civic Arts", "420 Market Street", "Portland, OR 97204", "jordan@example.org"]),
                row(["Morgan", "Chen", "Cedar Valley Library", "88 Oak Avenue", "Eugene, OR 97401", "morgan@example.org"]),
                row(["Taylor", "Brooks", "Hillside Print Guild", "15 Pine Terrace", "Bend, OR 97701", "taylor@example.org"]),
            ],
            preview: false,
            current_index: 0,
            source: None,
            folder: None,
            pictures: BTreeMap::new(),
        }
    }
}

fn norm(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// Other names a column of each kind goes by in address files.
const ALIASES: [(&str, &[&str]); 9] = [
    ("First Name", &["firstname", "first", "givenname", "forename"]),
    ("Last Name", &["lastname", "last", "surname", "familyname"]),
    ("Organization", &["organization", "organisation", "company", "companyname", "business"]),
    ("Street Address", &["streetaddress", "address", "address1", "addressline1", "street"]),
    ("City, State ZIP", &["citystatezip", "citystate"]),
    ("City", &["city", "town"]),
    ("State", &["state", "province", "region", "county"]),
    ("ZIP Code", &["zip", "zipcode", "postalcode", "postcode"]),
    ("Email", &["email", "emailaddress", "mail"]),
];

/// The codes that are built from several columns.
pub const COMPOSITE: [&str; 3] = ["Address Block", "Greeting Line", "Recipient Name"];

impl MailMergeState {
    pub fn empty() -> Self {
        Self { columns: Vec::new(), rows: Vec::new(), preview: false, current_index: 0, source: None, folder: None, pictures: BTreeMap::new() }
    }

    /// Give every row as many values as there are columns.
    pub fn square(&mut self) {
        self.columns.truncate(MAX_FIELDS);
        for r in &mut self.rows {
            r.values.resize(self.columns.len(), String::new());
        }
    }

    /// Replace the recipients by a table whose first record names the columns.
    pub fn load(&mut self, mut records: Vec<Vec<String>>, source: Option<String>) -> Result<usize, String> {
        records.retain(|r| r.iter().any(|v| !v.trim().is_empty()));
        if records.is_empty() {
            return Err("The file holds no records.".to_owned());
        }
        let header = records.remove(0);
        let mut columns: Vec<String> = Vec::new();
        for (i, h) in header.iter().take(MAX_FIELDS).enumerate() {
            let base = if h.trim().is_empty() { format!("Column {}", i + 1) } else { h.trim().replace(['<', '>'], "") };
            let mut name = base.clone();
            let mut n = 2;
            while columns.iter().any(|c| norm(c) == norm(&name)) {
                name = format!("{base} {n}");
                n += 1;
            }
            columns.push(name);
        }
        self.columns = columns;
        self.rows = records.into_iter().take(MAX_RECIPIENTS).map(MergeRow::new).collect();
        self.current_index = 0;
        self.source = source;
        self.square();
        Ok(self.rows.len())
    }

    /// Lists user tables in an Access `.mdb` or `.accdb` byte buffer.
    pub fn list_access_tables(bytes: &[u8]) -> Result<Vec<String>, String> {
        crate::access::list_tables(bytes)
    }

    /// Lists user tables in an Access `.mdb` or `.accdb` file on disk.
    pub fn list_access_tables_path(path: &Path) -> Result<Vec<String>, String> {
        crate::access::list_tables_path(path)
    }

    /// Loads a table (or the first user table when `table` is `None`) from Access `.mdb`/`.accdb` bytes.
    pub fn load_access_bytes(&mut self, bytes: &[u8], table: Option<&str>, source: Option<String>) -> Result<usize, String> {
        let parsed = crate::access::read_table(bytes, table)?;
        let label = source.or_else(|| Some(parsed.name.clone()));
        self.load(parsed.into_records(), label)
    }

    /// Loads a table (or the first user table when `table` is `None`) from an Access `.mdb`/`.accdb` file.
    pub fn load_access_path(&mut self, path: &Path, table: Option<&str>) -> Result<usize, String> {
        let parsed = crate::access::read_path(path, table)?;
        let label = path.file_name().map(|n| format!("{} ({})", n.to_string_lossy(), parsed.name));
        let count = self.load(parsed.into_records(), label)?;
        self.folder = path.parent().map(Path::to_path_buf);
        Ok(count)
    }

    /// Creates a recipient list from Access `.mdb`/`.accdb` bytes.
    pub fn from_access_bytes(bytes: &[u8], table: Option<&str>, source: Option<String>) -> Result<Self, String> {
        let mut state = Self::empty();
        state.load_access_bytes(bytes, table, source)?;
        Ok(state)
    }

    /// Creates a recipient list from an Access `.mdb`/`.accdb` file on disk.
    pub fn from_access_path(path: &Path, table: Option<&str>) -> Result<Self, String> {
        let mut state = Self::empty();
        state.load_access_path(path, table)?;
        Ok(state)
    }

    /// Loads recipients from any supported file path, dispatching `.mdb`/`.accdb` to the Access reader
    /// and all other formats through [`crate::import::read_recipient_list`].
    pub fn load_path(&mut self, path: &Path, table: Option<&str>) -> Result<usize, String> {
        if crate::access::is_access_path(path) {
            return self.load_access_path(path, table);
        }
        let records = crate::import::read_recipient_list(path)?;
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
        let count = self.load(records, name)?;
        self.folder = path.parent().map(Path::to_path_buf);
        Ok(count)
    }

    /// Creates a recipient list from any supported recipient file path.
    pub fn from_path(path: &Path) -> Result<Self, String> {
        let mut state = Self::empty();
        state.load_path(path, None)?;
        Ok(state)
    }

    /// Renames an existing column header when `name` is non-empty and does not collide with another column.
    pub fn rename_column(&mut self, index: usize, name: &str) -> bool {
        let clean = name.trim().replace(['<', '>'], "");
        if index >= self.columns.len() || clean.is_empty() {
            return false;
        }
        if self.columns.iter().enumerate().any(|(i, c)| i != index && norm(c) == norm(&clean)) {
            return false;
        }
        self.columns[index] = clean;
        true
    }

    /// Applies explicit source-to-target field mappings (e.g. `"CustFirst" -> "First Name"`).
    /// Returns how many columns were renamed.
    pub fn map_fields(&mut self, mapping: &BTreeMap<String, String>) -> usize {
        let mut changed = 0;
        for (src, dst) in mapping {
            let src_key = norm(src);
            if let Some(idx) = self.columns.iter().position(|c| norm(c) == src_key)
                && self.rename_column(idx, dst)
            {
                changed += 1;
            }
        }
        changed
    }

    /// Read the pictures that field `name` names into the publication, from the list's folder or
    /// `beside`. Returns how many are there now and the names of those that are not.
    pub fn gather_pictures(&mut self, name: &str, beside: Option<&Path>) -> (usize, Vec<String>) {
        let Some(c) = self.column(name) else { return (0, Vec::new()) };
        let wanted: BTreeSet<String> =
            self.rows.iter().filter_map(|r| r.values.get(c)).map(|v| v.trim().to_owned()).filter(|v| !v.is_empty()).collect();
        let folders: Vec<PathBuf> = self.folder.iter().cloned().chain(beside.map(Path::to_path_buf)).collect();
        let (mut found, mut missing) = (0, Vec::new());
        let mut room = MAX_PICTURES;
        for w in wanted {
            // Opening a file on a server that a list names would tell that server who is asking.
            if w.starts_with("\\\\") || w.starts_with("//") {
                missing.push(w);
                continue;
            }
            // A list made on Windows may name folders with backslashes.
            let names = [PathBuf::from(&w), PathBuf::from(w.replace('\\', "/"))];
            let places = names.iter().flat_map(|n| if n.is_absolute() { vec![n.clone()] } else { folders.iter().map(|f| f.join(n)).collect() });
            let read = places.filter(|p| p.is_file()).find_map(|p| crate::import::read_capped(&p).ok()).filter(|b| b.len() <= room);
            match read.filter(|b| crate::picture::decode(b).is_ok()) {
                Some(b) => {
                    room -= b.len();
                    found += 1;
                    self.pictures.insert(w, ImageBytes::new(b));
                }
                None if self.pictures.contains_key(&w) => found += 1,
                None => missing.push(w),
            }
        }
        (found, missing)
    }

    /// The picture field `name` stands for in `row`.
    pub fn picture(&self, row: usize, name: &str) -> Option<&ImageBytes> {
        self.pictures.get(self.rows.get(row)?.values.get(self.column(name)?)?.trim())
    }

    pub fn add_column(&mut self, name: &str) {
        if self.columns.len() < MAX_FIELDS && !name.trim().is_empty() && !self.columns.iter().any(|c| norm(c) == norm(name)) {
            self.columns.push(name.trim().to_owned());
            self.square();
        }
    }

    pub fn remove_column(&mut self, index: usize) {
        if index < self.columns.len() {
            self.columns.remove(index);
            for r in &mut self.rows {
                if index < r.values.len() {
                    r.values.remove(index);
                }
            }
        }
    }

    /// Rows that will be merged.
    pub fn included(&self) -> Vec<usize> {
        self.rows.iter().enumerate().filter(|(_, r)| r.include).map(|(i, _)| i).collect()
    }

    /// Step the preview to another included recipient.
    pub fn step(&mut self, by: isize) {
        let rows = self.included();
        if rows.is_empty() {
            return;
        }
        let at = rows.iter().position(|r| *r >= self.current_index).unwrap_or(rows.len() - 1);
        let to = (at as isize + by).clamp(0, rows.len() as isize - 1) as usize;
        self.current_index = rows[to];
    }

    pub fn sort_by(&mut self, column: usize, descending: bool) {
        self.rows.sort_by(|a, b| {
            let key = |r: &MergeRow| r.values.get(column).map(|v| v.to_lowercase()).unwrap_or_default();
            let (x, y) = (key(a), key(b));
            let o = match (x.trim().parse::<f64>(), y.trim().parse::<f64>()) {
                (Ok(x), Ok(y)) => x.total_cmp(&y),
                _ => x.cmp(&y),
            };
            if descending { o.reverse() } else { o }
        });
    }

    /// Include only the rows whose `column` passes `rule`.
    pub fn filter(&mut self, column: usize, rule: &FilterRule) {
        for r in &mut self.rows {
            r.include = rule.passes(r.values.get(column).map_or("", String::as_str));
        }
    }

    /// Untick rows equal to an earlier one; returns how many.
    pub fn exclude_duplicates(&mut self) -> usize {
        let mut seen = std::collections::HashSet::new();
        let mut gone = 0;
        for r in self.rows.iter_mut().filter(|r| r.include) {
            let key: Vec<String> = r.values.iter().map(|v| v.trim().to_lowercase()).collect();
            if !seen.insert(key) {
                r.include = false;
                gone += 1;
            }
        }
        gone
    }

    fn column(&self, name: &str) -> Option<usize> {
        let key = norm(name);
        self.columns.iter().position(|c| norm(c) == key).or_else(|| {
            let (_, alias) = ALIASES.iter().find(|(n, a)| norm(n) == key || a.contains(&key.as_str()))?;
            self.columns.iter().position(|c| alias.contains(&norm(c).as_str()))
        })
    }

    /// The text field `name` stands for in `row`; `None` when there is no such field.
    pub fn value(&self, row: usize, name: &str) -> Option<String> {
        let r = self.rows.get(row)?;
        let get = |n: &str| self.column(n).and_then(|c| r.values.get(c)).map(|v| v.trim().to_owned()).unwrap_or_default();
        let full = || {
            let name = format!("{} {}", get("First Name"), get("Last Name"));
            if name.trim().is_empty() { get("Full Name") } else { name.trim().to_owned() }
        };
        match norm(name).as_str() {
            "recipientname" => Some(full()),
            "greetingline" => {
                let mut first = get("First Name");
                if first.is_empty() {
                    first = get("Full Name");
                }
                Some(if first.is_empty() { "Dear Friend,".to_owned() } else { format!("Dear {first},") })
            }
            "addressblock" => {
                let mut city = get("City, State ZIP");
                if city.is_empty() {
                    let tail = format!("{} {}", get("State"), get("ZIP Code")).trim().to_owned();
                    city = [get("City"), tail].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ");
                }
                let lines = [full(), get("Organization"), get("Street Address"), city, get("Country")];
                Some(lines.into_iter().filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n"))
            }
            _ => self.column(name).map(|c| r.values.get(c).cloned().unwrap_or_default()),
        }
    }

    /// Every field code a user can insert.
    pub fn field_names(&self) -> Vec<String> {
        COMPOSITE.iter().map(|s| (*s).to_owned()).chain(self.columns.iter().cloned()).collect()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum FilterRule {
    Equals(String),
    NotEquals(String),
    Contains(String),
    IsBlank,
    IsNotBlank,
    GreaterThan(String),
    LessThan(String),
}

impl FilterRule {
    pub fn passes(&self, value: &str) -> bool {
        let v = value.trim().to_lowercase();
        let t = |s: &str| s.trim().to_lowercase();
        let order = |s: &str| match (v.parse::<f64>(), t(s).parse::<f64>()) {
            (Ok(a), Ok(b)) => a.total_cmp(&b),
            _ => v.cmp(&t(s)),
        };
        match self {
            Self::Equals(s) => v == t(s),
            Self::NotEquals(s) => v != t(s),
            Self::Contains(s) => v.contains(&t(s)),
            Self::IsBlank => v.is_empty(),
            Self::IsNotBlank => !v.is_empty(),
            Self::GreaterThan(s) => order(s).is_gt(),
            Self::LessThan(s) => order(s).is_lt(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(rows: &[&[&str]]) -> MailMergeState {
        let mut m = MailMergeState::empty();
        m.load(rows.iter().map(|r| r.iter().map(|s| (*s).to_owned()).collect()).collect(), None).unwrap();
        m
    }

    #[test]
    fn fields_match_by_meaning_not_spelling() {
        let m = table(&[&["first_name", "Surname", "Company", "City", "State", "Postal Code"], &["Ada", "King", "Engines", "London", "", "W1"]]);
        assert_eq!(m.value(0, "First Name").as_deref(), Some("Ada"));
        assert_eq!(m.value(0, "Last Name").as_deref(), Some("King"));
        assert_eq!(m.value(0, "surname").as_deref(), Some("King"));
        assert_eq!(m.value(0, "Address Block").as_deref(), Some("Ada King\nEngines\nLondon, W1"), "empty lines are left out");
        assert_eq!(m.value(0, "Nonsense"), None);
    }

    #[test]
    fn duplicate_and_blank_headers_get_their_own_names() {
        let m = table(&[&["Name", "", "name"], &["a", "b", "c"]]);
        assert_eq!(m.columns, ["Name", "Column 2", "name 2"]);
        assert_eq!(m.value(0, "name 2").as_deref(), Some("c"));
    }

    #[test]
    fn filters_sorting_and_duplicates() {
        let mut m = table(&[&["Name", "Age"], &["Bo", "9"], &["Al", "30"], &["bo", "9"], &["Cy", ""]]);
        m.sort_by(1, false);
        assert_eq!(m.rows.iter().map(|r| r.values[1].as_str()).collect::<Vec<_>>(), ["", "9", "9", "30"], "numbers sort as numbers");
        m.filter(1, &FilterRule::GreaterThan("10".into()));
        assert_eq!(m.included(), [3]);
        m.filter(1, &FilterRule::IsNotBlank);
        assert_eq!(m.included().len(), 3);
        assert_eq!(m.exclude_duplicates(), 1);
    }

    #[test]
    fn preview_steps_over_excluded_rows() {
        let mut m = table(&[&["N"], &["a"], &["b"], &["c"]]);
        m.rows[1].include = false;
        m.step(1);
        assert_eq!(m.current_index, 2);
        m.step(5);
        assert_eq!(m.current_index, 2);
        m.step(-1);
        assert_eq!(m.current_index, 0);
    }

    #[test]
    fn version_0_1_recipients_load_into_the_table() {
        let old = r#"{"recipients":[{"first_name":"Jo","last_name":"Li","organization":"O","address":"A","city_state_zip":"C","email":"e"}],"preview":true,"current_index":0}"#;
        let m: MailMergeState = serde_json::from_str(old).unwrap();
        assert!(m.preview);
        assert_eq!(m.value(0, "Recipient Name").as_deref(), Some("Jo Li"));
        assert_eq!(m.value(0, "City, State ZIP").as_deref(), Some("C"));
        let again: MailMergeState = serde_json::from_str(&serde_json::to_string(&m).unwrap()).unwrap();
        assert_eq!(again, m);
    }
}
