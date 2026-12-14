//! Backs up photos and videos from a phone folder to a folder on a drive.
//!
//! The phone is only ever read. On the drive, existing files are never changed,
//! replaced or removed.

pub mod backup;
pub mod drive;
pub mod media;
pub mod phone;
pub mod plan;
mod records;
pub mod scan;

/// A file found on the phone or the drive.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FileEntry {
    /// Path relative to the chosen folder, separated by `/`.
    pub path: String,
    pub size: u64,
    /// Seconds since the Unix epoch.
    pub modified: i64,
}

/// A file or folder that needs the user's attention.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Problem {
    pub path: String,
    pub reason: String,
}
