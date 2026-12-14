//! Describes the drive that holds the backup folder.

use std::ffi::OsString;
use std::fs;
use std::io;
use std::os::unix::ffi::OsStringExt;
use std::path::{Path, PathBuf};

/// Free space, in bytes, on the drive holding `folder`.
pub fn free_space(folder: &Path) -> io::Result<u64> {
    let stats = rustix::fs::statvfs(folder)?;
    Ok(stats.f_bavail.saturating_mul(stats.f_frsize))
}

/// The limits of the drive holding `folder`.
pub fn rules(folder: &Path) -> io::Result<DriveRules> {
    let folder = folder.canonicalize()?;
    let mounts = fs::read("/proc/self/mountinfo")?;
    let filesystem = filesystem(&mounts, &folder).unwrap_or_default();
    Ok(DriveRules::for_filesystem(&filesystem))
}

/// Finds the filesystem type of `path` in the contents of /proc/self/mountinfo.
fn filesystem(mounts: &[u8], path: &Path) -> Option<String> {
    mounts
        .split(|&b| b == b'\n')
        .filter_map(parse_mount)
        .filter(|mount| path.starts_with(&mount.folder))
        // The longest match is the innermost mount; later lines cover earlier ones.
        .max_by_key(|mount| mount.folder.as_os_str().len())
        .map(|mount| mount.filesystem)
}

struct Mount {
    folder: PathBuf,
    filesystem: String,
}

/// The folder is the fifth field, and the filesystem is the first after `-`.
fn parse_mount(line: &[u8]) -> Option<Mount> {
    let mut fields = line.split(|&b| b == b' ');
    let folder = unescape(fields.nth(4)?);
    let filesystem = fields.skip_while(|field| *field != b"-").nth(1)?;
    Some(Mount {
        folder: OsString::from_vec(folder).into(),
        filesystem: String::from_utf8_lossy(filesystem).into_owned(),
    })
}

/// Mount paths write spaces and similar characters as `\040`.
fn unescape(text: &[u8]) -> Vec<u8> {
    let mut result = Vec::new();
    let mut rest = text;
    while let Some((&first, tail)) = rest.split_first() {
        let code = (first == b'\\')
            .then(|| std::str::from_utf8(tail.get(..3)?).ok())
            .flatten()
            .and_then(|digits| u8::from_str_radix(digits, 8).ok());
        result.push(code.unwrap_or(first));
        rest = if code.is_some() { &tail[3..] } else { tail };
    }
    result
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
    fn finds_the_innermost_mount() {
        let mounts = b"29 1 8:1 / / rw,relatime shared:1 - ext4 /dev/a rw\n\
            90 29 8:2 / /mnt/My\\040Disk rw shared:2 - exfat /dev/b rw\n";
        let find = |path: &str| filesystem(mounts, Path::new(path)).unwrap();
        assert_eq!(find("/mnt/My Disk/Photos"), "exfat");
        assert_eq!(find("/mnt/My Disk 2"), "ext4");
    }
}
