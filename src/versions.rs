//! Older versions of saved files: before a file is written over, what it held is kept in the
//! program's own folder. The idea is NoteCraft's page versions.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use chrono::{DateTime, Local, NaiveDateTime};

const NAME: &str = "%Y-%m-%d %H.%M.%S";

pub struct Version {
    pub path: PathBuf,
    /// When it was saved.
    pub when: NaiveDateTime,
    pub bytes: u64,
}

pub fn root() -> Option<PathBuf> {
    craft_settings::paths::data_dir("pubcraft").map(|d| d.join("versions"))
}

/// One folder for each file, by its name and a number made of its whole path (FNV-1a).
fn folder(root: &Path, file: &Path) -> PathBuf {
    let full = std::path::absolute(file).unwrap_or_else(|_| file.to_path_buf());
    let hash = full.to_string_lossy().bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    root.join(format!("{}-{hash:016x}", file.file_stem().unwrap_or_default().to_string_lossy()))
}

/// What is kept of `file`, newest first.
pub fn list(root: &Path, file: &Path) -> Vec<Version> {
    let mut out: Vec<Version> = std::fs::read_dir(folder(root, file))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            let when = NaiveDateTime::parse_from_str(path.file_stem()?.to_str()?, NAME).ok()?;
            Some(Version { bytes: e.metadata().ok()?.len(), path, when })
        })
        .collect();
    out.sort_by_key(|v| std::cmp::Reverse(v.when));
    out
}

/// Keep what `file` holds now, and no more than `most` versions of it.
pub fn keep(root: &Path, file: &Path, most: usize) -> std::io::Result<()> {
    if most > 0 && file.is_file() {
        let bytes = std::fs::read(file)?;
        let last = list(root, file).into_iter().next();
        let known = last.is_some_and(|v| v.bytes == bytes.len() as u64 && std::fs::read(&v.path).is_ok_and(|b| b == bytes));
        if !known {
            let dir = folder(root, file);
            std::fs::create_dir_all(&dir)?;
            let saved: DateTime<Local> = std::fs::metadata(file)?.modified().unwrap_or_else(|_| SystemTime::now()).into();
            craft_atomic::atomic_write(&dir.join(format!("{}.pubx", saved.format(NAME))), &bytes).map_err(std::io::Error::other)?;
        }
    }
    for old in list(root, file).into_iter().skip(most) {
        std::fs::remove_file(old.path)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_save_replaces_is_kept_up_to_a_number() {
        let dir = std::env::temp_dir().join(format!("pubcraft-versions-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (root, file, other) = (dir.join("kept"), dir.join("a.pubx"), dir.join("sub").join("a.pubx"));
        keep(&root, &file, 3).unwrap();
        assert!(list(&root, &file).is_empty(), "there was nothing to keep");
        std::fs::create_dir_all(&dir).unwrap();
        for i in 0..5_u64 {
            std::fs::write(&file, format!("text {i}")).unwrap();
            let f = std::fs::File::options().write(true).open(&file).unwrap();
            f.set_modified(SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000 + i * 60)).unwrap();
            keep(&root, &file, 3).unwrap();
            // Saved again without a change: not kept twice.
            keep(&root, &file, 3).unwrap();
        }
        let texts: Vec<String> = list(&root, &file).iter().map(|v| std::fs::read_to_string(&v.path).unwrap()).collect();
        assert_eq!(texts, ["text 4", "text 3", "text 2"]);
        assert!(list(&root, &other).is_empty(), "a file of the same name elsewhere is another file");
        keep(&root, &file, 0).unwrap();
        assert!(list(&root, &file).is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
