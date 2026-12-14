//! Describes the drive that holds the backup folder.

use std::ffi::OsStr;
use std::fs;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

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
    let mut best: Option<(usize, String)> = None;
    for line in mounts.split(|&b| b == b'\n') {
        let fields: Vec<&[u8]> = line.split(|&b| b == b' ').collect();
        let separator = fields.iter().position(|f| *f == b"-");
        let (Some(mount), Some(separator)) = (fields.get(4), separator) else {
            continue;
        };
        let Some(kind) = fields.get(separator + 1) else {
            continue;
        };
        let mount = unescape(mount);
        // The longest match is the innermost mount; later lines cover earlier ones.
        if path.starts_with(OsStr::from_bytes(&mount))
            && best.as_ref().is_none_or(|(len, _)| mount.len() >= *len)
        {
            best = Some((mount.len(), String::from_utf8_lossy(kind).into_owned()));
        }
    }
    best.map(|(_, kind)| kind)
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
