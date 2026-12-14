//! Describes the drive that holds the backup folder.

use std::io;
use std::path::Path;

use crate::platform;

/// Free space, in bytes, on the drive holding `folder`.
pub fn free_space(folder: &Path) -> io::Result<u64> {
    platform::free_space(folder)
}

/// The limits of the drive holding `folder`.
pub fn rules(folder: &Path) -> io::Result<DriveRules> {
    let rules = DriveRules::for_filesystem(&platform::filesystem(folder)?);
    Ok(DriveRules {
        // Windows restricts names on every drive, and ignores case.
        ignores_case: rules.ignores_case || cfg!(windows),
        restricts_names: rules.restricts_names || cfg!(windows),
        ..rules
    })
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
    /// Rules for a filesystem type as Linux or Windows names it, e.g. `vfat` or
    /// `FAT32`.
    pub fn for_filesystem(name: &str) -> Self {
        match name.to_lowercase().as_str() {
            "vfat" | "msdos" | "fat" | "fat32" => Self {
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

    /// Two paths with the same key are the same file on this drive.
    pub fn key(&self, path: &str) -> String {
        if self.ignores_case {
            path.to_lowercase()
        } else {
            path.into()
        }
    }

    pub fn allows_size(&self, size: u64) -> bool {
        self.max_file_size.is_none_or(|max| size <= max)
    }

    pub fn allows_name(&self, path: &str) -> bool {
        !self.restricts_names
            || path.split('/').all(|part| {
                !part.ends_with(['.', ' '])
                    && !part
                        .chars()
                        .any(|c| c.is_control() || r#""*:<>?\|"#.contains(c))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_drives_on_linux_and_windows() {
        for (linux, windows) in [("vfat", "FAT32"), ("exfat", "exFAT"), ("ntfs3", "NTFS")] {
            let rules = DriveRules::for_filesystem(linux);
            assert_eq!(rules, DriveRules::for_filesystem(windows));
            assert!(rules.ignores_case);
        }
    }
}
