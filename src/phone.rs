//! Finds the photos and videos in a phone folder.
//!
//! The phone is connected in "File transfer" mode, so the desktop shows it as
//! an ordinary, if slow, folder.

use std::io;
use std::path::Path;

use crate::media::{Kind, classify};
use crate::{FileEntry, Problem};

#[derive(Debug, Default, PartialEq, Eq)]
pub struct PhoneScan {
    pub media: Vec<FileEntry>,
    /// Files that are not a supported photo or video type.
    pub ignored: Vec<String>,
    pub problems: Vec<Problem>,
}

pub fn scan(folder: &Path) -> io::Result<PhoneScan> {
    let found = crate::scan::scan(folder)?;
    let mut result = PhoneScan {
        problems: found.problems,
        ..Default::default()
    };
    for file in found.files {
        match classify(&file.path) {
            Kind::Media => result.media.push(file),
            Kind::Other => result.ignored.push(file.path),
            Kind::System => {}
        }
    }
    Ok(result)
}
