//! Lists the contents of a folder, on the phone or the drive.

use std::fs;
use std::io;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::{FileEntry, Problem};

#[derive(Debug, Clone, Default)]
pub struct Scan {
    pub files: Vec<FileEntry>,
    /// Folders, links and so on: names that are in use but are not ordinary files.
    pub other: Vec<String>,
    pub problems: Vec<Problem>,
}

/// Lists everything in a folder. Links are not followed.
///
/// Fails only if the folder itself cannot be read. Unreadable subfolders, such
/// as `lost+found`, are reported in `problems`.
pub fn scan(root: &Path) -> io::Result<Scan> {
    let mut result = Scan::default();
    let mut pending = vec![(fs::read_dir(root)?, String::new())];
    while let Some((folder, prefix)) = pending.pop() {
        for item in folder {
            let item = match item {
                Ok(item) => item,
                Err(error) => {
                    result.problems.push(problem(&prefix, &error));
                    continue;
                }
            };
            let name = item.file_name();
            let Some(name) = name.to_str() else {
                result.problems.push(Problem {
                    path: format!("{prefix}{}", name.to_string_lossy()),
                    reason: "The name contains invalid characters".into(),
                });
                continue;
            };
            let path = format!("{prefix}{name}");
            // DirEntry::metadata does not follow links.
            let metadata = match item.metadata() {
                Ok(metadata) => metadata,
                Err(error) => {
                    result.problems.push(problem(&path, &error));
                    result.other.push(path);
                    continue;
                }
            };
            if metadata.is_file() {
                let modified = metadata.modified().map_or(0, seconds);
                result.files.push(FileEntry {
                    path,
                    size: metadata.len(),
                    modified,
                });
                continue;
            }
            if metadata.is_dir() {
                match fs::read_dir(item.path()) {
                    Ok(folder) => pending.push((folder, format!("{path}/"))),
                    Err(error) => result.problems.push(problem(&path, &error)),
                }
            }
            result.other.push(path);
        }
    }
    Ok(result)
}

/// Whole seconds since the Unix epoch, or 0 for anything earlier.
pub(crate) fn seconds(time: SystemTime) -> i64 {
    time.duration_since(UNIX_EPOCH)
        .map_or(0, |age| age.as_secs() as i64)
}

fn problem(path: &str, error: &io::Error) -> Problem {
    Problem {
        path: path.into(),
        reason: format!("Could not be read: {error}"),
    }
}
