//! Remembers which copies have been checked, so that later backups do not have
//! to read every file again.
//!
//! Stored in the backup folder, one JSON object per line. A damaged or missing
//! line only means that a file is checked again.

use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Read, Seek, Write};
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::FileEntry;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    /// Path on the phone.
    pub source: String,
    /// Path on the drive.
    pub destination: String,
    pub size: u64,
    pub source_modified: i64,
    pub destination_modified: i64,
    pub sha256: String,
}

pub struct Records {
    file: File,
    by_destination: HashMap<String, Record>,
}

impl Records {
    /// Opens the records, and holds them so that two backups cannot run at once.
    pub fn open(path: &Path) -> io::Result<Self> {
        let mut file = File::options()
            .read(true)
            .append(true)
            .create(true)
            .open(path)?;
        file.try_lock().map_err(|error| match error {
            std::fs::TryLockError::WouldBlock => {
                io::Error::other("Another backup to this folder is already running")
            }
            std::fs::TryLockError::Error(error) => error,
        })?;
        let mut data = Vec::new();
        file.rewind()?;
        file.read_to_end(&mut data)?;
        if data.last().is_some_and(|&b| b != b'\n') {
            // The last backup was cut off part-way through a line.
            file.write_all(b"\n")?;
        }
        let by_destination = data
            .split(|&b| b == b'\n')
            .filter_map(|line| serde_json::from_slice::<Record>(line).ok())
            .map(|record| (record.destination.clone(), record))
            .collect();
        Ok(Self {
            file,
            by_destination,
        })
    }

    /// Whether this copy was checked before and neither file has changed since.
    pub fn is_verified(&self, source: &FileEntry, destination: &FileEntry) -> bool {
        self.by_destination
            .get(&destination.path)
            .is_some_and(|record| {
                record.source == source.path
                    && record.size == source.size
                    && record.size == destination.size
                    && record.source_modified == source.modified
                    && record.destination_modified == destination.modified
            })
    }

    pub fn add(&mut self, record: Record) -> io::Result<()> {
        let mut line = serde_json::to_vec(&record)?;
        line.push(b'\n');
        self.file.write_all(&line)?;
        self.by_destination
            .insert(record.destination.clone(), record);
        Ok(())
    }
}
