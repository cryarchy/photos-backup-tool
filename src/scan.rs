//! Lists the contents of a folder, on the phone or the drive.

use std::collections::HashMap;
use std::fs::{self, DirEntry, Metadata, ReadDir};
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

/// A folder still to be looked through, and the start of the paths inside it.
type Pending = (ReadDir, String);

/// Lists everything in a folder. Links are not followed.
///
/// Fails only if the folder itself cannot be read. Unreadable subfolders, such
/// as `lost+found`, are reported in `problems`. `on_entry` is called with the
/// number of files found so far.
pub fn scan(root: &Path, on_entry: &mut dyn FnMut(usize)) -> io::Result<Scan> {
    let mut result = Scan::default();
    let mut pending: Vec<Pending> = vec![(fs::read_dir(root)?, String::new())];
    while let Some((folder, prefix)) = pending.pop() {
        for entry in folder {
            match entry {
                Ok(entry) => pending.extend(result.add(&entry, &prefix)),
                Err(error) => result.add_unreadable(&prefix, &error),
            }
            on_entry(result.files.len());
        }
    }
    Ok(result)
}

impl Scan {
    pub fn file(&self, path: &str) -> Option<&FileEntry> {
        self.files.get(path)
    }

    /// Adds one entry. If it is a folder, returns it to be looked through.
    fn add(&mut self, entry: &DirEntry, prefix: &str) -> Option<Pending> {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            let path = format!("{prefix}{}", name.to_string_lossy());
            let reason = "The name contains invalid characters";
            self.problems.push(Problem::new(path, reason));
            return None;
        };
        let path = format!("{prefix}{name}");
        // DirEntry::metadata does not follow links.
        match entry.metadata() {
            Ok(metadata) if metadata.is_file() => {
                self.add_file(path, &metadata);
                None
            }
            Ok(metadata) if metadata.is_dir() => self.add_folder(path, entry),
            Ok(_) => {
                self.other.push(path);
                None
            }
            Err(error) => {
                self.add_unreadable(&path, &error);
                self.other.push(path);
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

    fn add_folder(&mut self, path: String, entry: &DirEntry) -> Option<Pending> {
        let contents = fs::read_dir(entry.path())
            .inspect_err(|error| self.add_unreadable(&path, error))
            .ok()
            .map(|contents| (contents, format!("{path}/")));
        self.other.push(path);
        contents
    }

    fn add_unreadable(&mut self, path: &str, error: &io::Error) {
        let reason = format!("Could not be read: {error}");
        self.problems.push(Problem::new(path, reason));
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
