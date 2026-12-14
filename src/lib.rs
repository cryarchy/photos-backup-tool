//! Finds photos and videos on the phone, compares them with the backup folder
//! and decides what to copy. Nothing in this crate writes to either side yet.

pub mod drive;
pub mod media;
pub mod phone;
pub mod plan;

/// A file found on the phone or the drive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileEntry {
    /// Path relative to the chosen folder, separated by `/`.
    pub path: String,
    pub size: u64,
    /// Seconds since the Unix epoch.
    pub modified: i64,
}

/// A file or folder that needs the user's attention.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub path: String,
    pub reason: String,
}
