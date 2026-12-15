//! Backs up photos and videos from a phone folder to a folder on a drive.
//!
//! The phone is only ever read. On the drive, existing files are never changed,
//! replaced or removed.
//!
//! [`job::Job`] is the way in: prepare one, show its preview, then run it.

pub mod adb;
mod app_folder;
pub mod backup;
mod checksum;
mod copier;
mod drive;
mod failure;
pub mod format;
pub mod job;
mod media;
mod patience;
pub mod phone;
mod phone_file;
mod plan;
mod platform;
pub mod progress;
mod records;
mod scan;
pub mod settings;

/// A file found on the phone or the drive.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FileEntry {
    /// Path relative to the chosen folder, separated by `/`.
    pub path: String,
    pub size: u64,
    /// Seconds since the Unix epoch.
    pub modified: i64,
}

/// A phone file and its place in the backup folder.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Pairing {
    pub source: FileEntry,
    /// Path relative to the backup folder.
    pub destination: String,
}

/// A file or folder that needs the user's attention.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Problem {
    pub path: String,
    pub reason: String,
}

impl Problem {
    pub fn new(path: impl Into<String>, reason: impl ToString) -> Self {
        Self {
            path: path.into(),
            reason: reason.to_string(),
        }
    }
}

/// Total size of the files to be read from the phone.
pub(crate) fn total_size(pairings: &[Pairing]) -> u64 {
    pairings.iter().map(|pairing| pairing.source.size).sum()
}
