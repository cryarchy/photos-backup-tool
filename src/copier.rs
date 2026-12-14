//! Copies one file so that it only gets its final name once it is known to be
//! complete and correct.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, UNIX_EPOCH};

use rustix::fs::{Advice, CWD, RenameFlags, fadvise, renameat_with};
use rustix::io::Errno;

use crate::FileEntry;
use crate::checksum::{self, OnRead};
use crate::failure::Failure;

/// Copies `source`, described by `entry`, to `destination` by way of `partial`,
/// which must be on the same drive. Returns the checksum.
pub fn copy(
    source: &Path,
    entry: &FileEntry,
    partial: &Path,
    destination: &Path,
    cancel: &AtomicBool,
    on_read: OnRead,
) -> Result<String, Failure> {
    let result = write(source, entry, partial, cancel, on_read).and_then(|checksum| {
        confirm(partial, entry.size, &checksum, cancel)?;
        put_in_place(partial, destination)?;
        Ok(checksum)
    });
    if result.is_err() {
        let _ = fs::remove_file(partial);
    }
    result
}

/// Copies the contents and date, and makes sure they have reached the drive.
fn write(
    source: &Path,
    entry: &FileEntry,
    partial: &Path,
    cancel: &AtomicBool,
    on_read: OnRead,
) -> Result<String, Failure> {
    let source = File::open(source)?;
    let mut output = File::create(partial)?;
    let checksum = checksum::of_stream(source, entry.size, cancel, |chunk| {
        output.write_all(chunk)?;
        on_read(chunk.len() as u64);
        Ok(())
    })?;
    let modified = Duration::from_secs(entry.modified.max(0) as u64);
    output.set_modified(UNIX_EPOCH + modified)?;
    output.sync_all()?;
    // Forget the copy held in memory, so that confirming it reads the drive.
    // Failing to do so only makes that check weaker.
    let _ = fadvise(&output, 0, None, Advice::DontNeed);
    Ok(checksum)
}

fn confirm(path: &Path, size: u64, expected: &str, cancel: &AtomicBool) -> Result<(), Failure> {
    if checksum::of_file(path, size, cancel, &mut |_| {})? == expected {
        Ok(())
    } else {
        Err(Failure::File("The copy did not match the original".into()))
    }
}

fn put_in_place(partial: &Path, destination: &Path) -> io::Result<()> {
    if let Some(folder) = destination.parent() {
        fs::create_dir_all(folder)?;
    }
    rename_without_replacing(partial, destination)
}

fn rename_without_replacing(from: &Path, to: &Path) -> io::Result<()> {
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
