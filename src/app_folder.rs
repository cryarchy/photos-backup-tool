//! The app's own hidden folder, inside the backup folder.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const NAME: &str = ".photos-backup-tool";

pub struct AppFolder(PathBuf);

impl AppFolder {
    /// Fails if the backup folder is missing, as the drive is then not connected.
    pub fn open(backup_folder: &Path) -> io::Result<Self> {
        let path = backup_folder.join(NAME);
        match fs::create_dir(&path) {
            Err(error) if error.kind() != io::ErrorKind::AlreadyExists => Err(error),
            _ => Ok(Self(path)),
        }
    }

    /// Where the file being copied is kept until it is complete.
    pub fn partial(&self) -> PathBuf {
        self.0.join("partial")
    }

    pub fn records(&self) -> PathBuf {
        self.0.join("checked.jsonl")
    }
}
