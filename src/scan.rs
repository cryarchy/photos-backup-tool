//! Lists the contents of a folder, on the phone or the drive.

use std::collections::HashMap;
use std::fs::{self, DirEntry, Metadata};
use std::io;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::{FileEntry, Problem};

#[derive(Debug, Default)]
pub struct Scan {
    /// Ordinary files, by path.
    pub files: HashMap<String, FileEntry>,
    /// Folders, links and so on: names that are in use but are not ordinary files.
    pub other: Vec<String>,
    pub problems: Vec<Problem>,
}

/// What a scan has found so far.
pub struct Found<'a> {
    /// The folder being looked through. Empty for the chosen folder itself.
    pub folder: &'a str,
    pub files: usize,
}

pub type OnFound<'a> = &'a mut dyn FnMut(Found);

/// Lists everything in a folder. Links are not followed.
///
/// Fails only if the folder itself cannot be read. Unreadable subfolders, such
/// as `lost+found`, are reported in `problems`.
pub fn scan(root: &Path, on_found: OnFound) -> io::Result<Scan> {
    fs::read_dir(root)?;
    let mut result = Scan::default();
    let mut pending = vec![String::new()];
    while let Some(folder) = pending.pop() {
        pending.extend(result.add_contents(root, &folder, on_found));
    }
    Ok(result)
}

impl Scan {
    pub fn file(&self, path: &str) -> Option<&FileEntry> {
        self.files.get(path)
    }

    /// Adds everything directly inside `folder`, and returns its subfolders.
    fn add_contents(&mut self, root: &Path, folder: &str, on_found: OnFound) -> Vec<String> {
        let mut report = |files| on_found(Found { folder, files });
        // Opening a large folder on a phone is slow, so say which one it is first.
        report(self.files.len());
        let entries = match fs::read_dir(root.join(folder)) {
            Ok(entries) => entries,
            Err(error) => {
                self.add_unreadable(folder, &error);
                return Vec::new();
            }
        };
        let mut subfolders = Vec::new();
        for entry in entries {
            match entry {
                Ok(entry) => subfolders.extend(self.add(&entry, folder)),
                Err(error) => self.add_unreadable(folder, &error),
            }
            report(self.files.len());
        }
        subfolders
    }

    /// Adds one entry. If it is a folder, returns its path.
    fn add(&mut self, entry: &DirEntry, folder: &str) -> Option<String> {
        let name = entry.file_name();
        let path = join(folder, &name.to_string_lossy());
        if name.to_str().is_none() {
            let reason = "The name contains invalid characters";
            self.problems.push(Problem::new(path, reason));
            return None;
        }
        // DirEntry::metadata does not follow links.
        let metadata = match entry.metadata() {
            Ok(metadata) if metadata.is_file() => {
                self.add_file(path, &metadata);
                return None;
            }
            metadata => metadata,
        };
        self.other.push(path.clone());
        match metadata {
            Ok(metadata) => metadata.is_dir().then_some(path),
            Err(error) => {
                self.add_unreadable(&path, &error);
                None
            }
        }
    }

    fn add_file(&mut self, path: String, metadata: &Metadata) {
        let file = FileEntry {
            path: path.clone(),
            size: metadata.len(),
            modified: metadata.modified().map_or(0, seconds),
        };
        self.files.insert(path, file);
    }

    fn add_unreadable(&mut self, path: &str, error: &io::Error) {
        let reason = format!("Could not be read: {error}");
        self.problems.push(Problem::new(path, reason));
    }
}

/// Paths always use `/`, whatever the system uses.
fn join(folder: &str, name: &str) -> String {
    if folder.is_empty() {
        name.into()
    } else {
        format!("{folder}/{name}")
    }
}

/// Whole seconds since the Unix epoch, or 0 for anything earlier.
pub fn seconds(time: SystemTime) -> i64 {
    time.duration_since(UNIX_EPOCH)
        .map_or(0, |age| age.as_secs() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_files_and_names_in_use() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("Camera/folder.jpg")).unwrap();
        fs::write(dir.path().join("Camera/a.jpg"), "12345").unwrap();

        let mut found = scan(dir.path(), &mut |_| {}).unwrap();
        found.other.sort();
        assert_eq!(found.files.len(), 1);
        assert_eq!(found.file("Camera/a.jpg").unwrap().size, 5);
        assert!(found.file("Camera/a.jpg").unwrap().modified > 1_700_000_000);
        assert_eq!(found.other, ["Camera", "Camera/folder.jpg"]);

        assert!(scan(&dir.path().join("missing"), &mut |_| {}).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn does_not_follow_links() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("a.jpg"), "12345").unwrap();
        std::os::unix::fs::symlink("a.jpg", dir.path().join("link.jpg")).unwrap();
        let found = scan(dir.path(), &mut |_| {}).unwrap();
        assert_eq!(found.files.len(), 1);
        assert_eq!(found.other, ["link.jpg"]);
    }
}
