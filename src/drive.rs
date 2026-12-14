//! Reads the backup folder and describes the limits of the drive it is on.

use std::fs;
use std::io;
use std::path::Path;
use std::time::UNIX_EPOCH;

use crate::{FileEntry, Problem};

#[derive(Debug, Default)]
pub struct DriveScan {
    pub files: Vec<FileEntry>,
    /// Folders, links and so on: names that are taken but hold no backup.
    pub other: Vec<String>,
    pub problems: Vec<Problem>,
}

/// Lists everything in the backup folder. Links are not followed.
///
/// Fails only if the folder itself cannot be read. Unreadable subfolders, such
/// as `lost+found`, are reported in `problems`.
pub fn scan(root: &Path) -> io::Result<DriveScan> {
    let mut result = DriveScan::default();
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
            // Names that are not valid text cannot match a phone file.
            let Some(name) = name.to_str() else { continue };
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
                let modified = metadata
                    .modified()
                    .ok()
                    .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                    .map_or(0, |age| age.as_secs() as i64);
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

fn problem(path: &str, error: &io::Error) -> Problem {
    Problem {
        path: path.into(),
        reason: format!("Could not be read: {error}"),
    }
}

/// What the drive's format allows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DriveRules {
    /// `IMG.jpg` and `img.jpg` are the same file.
    pub ignores_case: bool,
    /// Characters such as `:` and `?` are not allowed in names.
    pub restricts_names: bool,
    pub max_file_size: Option<u64>,
}

impl DriveRules {
    /// Rules for a filesystem type as Linux names it, e.g. `vfat` or `exfat`.
    pub fn for_filesystem(name: &str) -> Self {
        match name {
            "vfat" | "msdos" => Self {
                ignores_case: true,
                restricts_names: true,
                max_file_size: Some(u32::MAX as u64),
            },
            "exfat" => Self {
                ignores_case: true,
                restricts_names: true,
                max_file_size: None,
            },
            // `fuseblk` is usually NTFS. Assuming case is ignored is the safe choice.
            "ntfs" | "ntfs3" | "fuseblk" => Self {
                ignores_case: true,
                ..Self::default()
            },
            _ => Self::default(),
        }
    }

    pub(crate) fn allows_name(&self, path: &str) -> bool {
        !self.restricts_names
            || path.split('/').all(|part| {
                !part.ends_with(['.', ' '])
                    && !part
                        .chars()
                        .any(|c| c.is_control() || r#""*:<>?\|"#.contains(c))
            })
    }
}
