use std::ffi::OsString;
use std::fs::{self, File};
use std::io;
use std::os::unix::ffi::OsStringExt;
use std::path::{Path, PathBuf};

use rustix::fs::{Advice, CWD, RenameFlags, fadvise, renameat_with, statvfs, syncfs};
use rustix::io::Errno;

pub fn free_space(folder: &Path) -> io::Result<u64> {
    let stats = statvfs(folder)?;
    Ok(stats.f_bavail.saturating_mul(stats.f_frsize))
}

pub fn filesystem(folder: &Path) -> io::Result<String> {
    let folder = folder.canonicalize()?;
    let mounts = fs::read("/proc/self/mountinfo")?;
    Ok(find_filesystem(&mounts, &folder).unwrap_or_default())
}

/// Failing to do this only makes checking a copy less thorough.
pub fn forget_cached(file: &File) {
    let _ = fadvise(file, 0, None, Advice::DontNeed);
}

pub fn rename_without_replacing(from: &Path, to: &Path) -> io::Result<()> {
    match renameat_with(CWD, from, CWD, to, RenameFlags::NOREPLACE) {
        // Some drive formats do not support this, so check first instead.
        Err(Errno::INVAL | Errno::NOSYS | Errno::OPNOTSUPP) => match fs::symlink_metadata(to) {
            Ok(_) => Err(io::ErrorKind::AlreadyExists.into()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => fs::rename(from, to),
            Err(error) => Err(error),
        },
        result => Ok(result?),
    }
}

pub fn save_names(folder: &Path) -> io::Result<()> {
    Ok(syncfs(File::open(folder)?)?)
}

/// Finds the filesystem type of `path` in the contents of /proc/self/mountinfo.
fn find_filesystem(mounts: &[u8], path: &Path) -> Option<String> {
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

pub fn without_window(_command: &mut std::process::Command) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_innermost_mount() {
        let mounts = b"29 1 8:1 / / rw,relatime shared:1 - ext4 /dev/a rw\n\
            90 29 8:2 / /mnt/My\\040Disk rw shared:2 - exfat /dev/b rw\n";
        let find = |path: &str| find_filesystem(mounts, Path::new(path)).unwrap();
        assert_eq!(find("/mnt/My Disk/Photos"), "exfat");
        assert_eq!(find("/mnt/My Disk 2"), "ext4");
    }
}
