//! Describes how far a backup has got.

use crate::{FileEntry, Pairing, total_size};

/// How far the search for files has got.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Search {
    pub device: Device,
    /// The folder being looked through. Empty for the chosen folder itself.
    pub folder: String,
    /// Files found on this device so far.
    pub files: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Device {
    Drive,
    Phone,
}

impl Device {
    pub fn name(self) -> &'static str {
        match self {
            Self::Drive => "drive",
            Self::Phone => "phone",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// Comparing files that are already on the drive with the phone.
    Checking,
    Copying,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Progress {
    pub stage: Stage,
    /// Path of the current file on the phone.
    pub file: String,
    pub file_size: u64,
    /// How much of the current file has been read from the phone.
    pub file_bytes_done: u64,
    /// Files finished in this stage, including any that failed.
    pub files_done: usize,
    pub files_total: usize,
    pub bytes_done: u64,
    pub bytes_total: u64,
}

impl Progress {
    /// How much of this stage is done, from 0 to 100.
    pub fn percent(&self) -> f64 {
        if self.bytes_total > 0 {
            percent(self.bytes_done, self.bytes_total)
        } else {
            percent(self.files_done as u64, self.files_total as u64)
        }
    }

    /// How much of the current file has been read, from 0 to 100.
    pub fn file_percent(&self) -> f64 {
        percent(self.file_bytes_done, self.file_size)
    }

    /// Whether the whole file has been read, so that only saving it and checking
    /// the copy are left. This takes a while for a large video.
    pub fn is_finishing_file(&self) -> bool {
        self.file_bytes_done == self.file_size
    }
}

fn percent(done: u64, total: u64) -> f64 {
    if total == 0 {
        return 100.0;
    }
    100.0 * done as f64 / total as f64
}

pub type OnProgress<'a> = &'a mut dyn FnMut(Progress);

/// Keeps count during one stage, and reports every change.
pub struct Tracker<'a> {
    current: Progress,
    /// What `bytes_done` was before the current file.
    file_start: u64,
    on_progress: OnProgress<'a>,
}

impl<'a> Tracker<'a> {
    pub fn new(stage: Stage, items: &[Pairing], on_progress: OnProgress<'a>) -> Self {
        Self {
            current: Progress {
                stage,
                file: String::new(),
                file_size: 0,
                file_bytes_done: 0,
                files_done: 0,
                files_total: items.len(),
                bytes_done: 0,
                bytes_total: total_size(items),
            },
            file_start: 0,
            on_progress,
        }
    }

    pub fn start(&mut self, file: &FileEntry) {
        self.current.file.clone_from(&file.path);
        self.current.file_size = file.size;
        self.file_start = self.current.bytes_done;
        self.set_file_bytes(0);
    }

    pub fn advance(&mut self, bytes: u64) {
        // A file that grew since it was listed must not push past the total.
        let done = self.current.file_bytes_done + bytes;
        self.set_file_bytes(done.min(self.current.file_size));
    }

    /// Finishes the current file, even if it was not read completely.
    pub fn finish(&mut self) {
        self.current.files_done += 1;
        self.set_file_bytes(self.current.file_size);
    }

    fn set_file_bytes(&mut self, bytes: u64) {
        self.current.file_bytes_done = bytes;
        self.current.bytes_done = self.file_start + bytes;
        (self.on_progress)(self.current.clone());
    }
}
