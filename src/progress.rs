//! Describes how far a backup has got.

use crate::{FileEntry, Pairing, total_size};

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
    /// Files finished in this stage, including any that failed.
    pub files_done: usize,
    pub files_total: usize,
    pub bytes_done: u64,
    pub bytes_total: u64,
}

impl Progress {
    /// How much of this stage is done, from 0 to 100.
    pub fn percent(&self) -> f64 {
        let (done, total) = if self.bytes_total > 0 {
            (self.bytes_done as f64, self.bytes_total as f64)
        } else {
            (self.files_done as f64, self.files_total.max(1) as f64)
        };
        100.0 * done / total
    }
}

pub type OnProgress<'a> = &'a mut dyn FnMut(Progress);

/// Keeps count during one stage, and reports every change.
pub struct Tracker<'a> {
    current: Progress,
    /// What `bytes_done` will be once the current file is finished.
    file_end: u64,
    on_progress: OnProgress<'a>,
}

impl<'a> Tracker<'a> {
    pub fn new(stage: Stage, items: &[Pairing], on_progress: OnProgress<'a>) -> Self {
        Self {
            current: Progress {
                stage,
                file: String::new(),
                files_done: 0,
                files_total: items.len(),
                bytes_done: 0,
                bytes_total: total_size(items),
            },
            file_end: 0,
            on_progress,
        }
    }

    pub fn start(&mut self, file: &FileEntry) {
        self.current.file.clone_from(&file.path);
        self.file_end += file.size;
        self.report();
    }

    pub fn advance(&mut self, bytes: u64) {
        // A file that grew since it was listed must not push past the total.
        self.current.bytes_done = (self.current.bytes_done + bytes).min(self.file_end);
        self.report();
    }

    /// Finishes the current file, even if it was not read completely.
    pub fn finish(&mut self) {
        self.current.bytes_done = self.file_end;
        self.current.files_done += 1;
        self.report();
    }

    fn report(&mut self) {
        (self.on_progress)(self.current.clone());
    }
}
