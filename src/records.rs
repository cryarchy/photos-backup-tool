//! Remembers which copies have been checked, so that later backups do not have
//! to read every file again.
//!
//! Stored in the backup folder, one JSON object per line. A damaged or missing
//! line only means that a file is checked again.

use std::collections::HashMap;
use std::fs::{File, TryLockError};
use std::io::{self, Read, Write};
use std::path::Path;
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

use crate::scan::seconds;
use crate::{FileEntry, Pairing};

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

impl Record {
    pub fn new(pairing: &Pairing, destination_modified: SystemTime, sha256: String) -> Self {
        Self {
            source: pairing.source.path.clone(),
            destination: pairing.destination.clone(),
            size: pairing.source.size,
            source_modified: pairing.source.modified,
            destination_modified: seconds(destination_modified),
            sha256,
        }
    }
}

impl Records {
    /// Opens the records, and holds them so that two backups cannot run at once.
    pub fn open(path: &Path) -> io::Result<Self> {
        let mut file = File::options()
            .read(true)
            .append(true)
            .create(true)
            .open(path)?;
        lock(&file)?;
        let mut data = Vec::new();
        file.read_to_end(&mut data)?;
        end_last_line(&mut file, &data)?;
        Ok(Self {
            file,
            by_destination: parse(&data),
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

fn lock(file: &File) -> io::Result<()> {
    file.try_lock().map_err(|error| match error {
        TryLockError::WouldBlock => {
            io::Error::other("Another backup to this folder is already running")
        }
        TryLockError::Error(error) => error,
    })
}

/// A backup that was cut off can leave half a line, which must not run into the
/// next record.
fn end_last_line(file: &mut File, data: &[u8]) -> io::Result<()> {
    match data.last() {
        None | Some(b'\n') => Ok(()),
        Some(_) => file.write_all(b"\n"),
    }
}

fn parse(data: &[u8]) -> HashMap<String, Record> {
    data.split(|&b| b == b'\n')
        .filter_map(|line| serde_json::from_slice::<Record>(line).ok())
        .map(|record| (record.destination.clone(), record))
        .collect()
}
