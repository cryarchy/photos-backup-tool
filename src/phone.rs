//! Finds the phone, and the photos and videos in a phone folder.
//!
//! The phone is reached in one of two ways. In "File transfer" mode the desktop
//! shows it as an ordinary, if slow, folder. With USB debugging, see [`Adb`].

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use crate::adb::{self, Adb};
use crate::media::{Kind, classify};
use crate::phone_file::PhoneFile;
use crate::scan::{self, OnFound, Scan};
use crate::{FileEntry, Problem};

/// The chosen phone folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PhoneFolder {
    /// A folder on this computer, such as a phone in "File transfer" mode.
    Shared(PathBuf),
    /// A folder on the phone, such as `/sdcard/DCIM`, reached by USB debugging.
    UsbDebugging(String),
}

impl From<&Path> for PhoneFolder {
    fn from(folder: &Path) -> Self {
        Self::Shared(folder.to_owned())
    }
}

impl PhoneFolder {
    /// The folder as the user knows it.
    pub fn describe(&self) -> String {
        match self {
            Self::Shared(folder) => describe(folder),
            Self::UsbDebugging(folder) => adb::describe(folder),
        }
    }
}

/// An opened phone folder.
#[derive(Debug, Clone)]
pub(crate) enum Source {
    Shared(PathBuf),
    UsbDebugging(Adb, String),
}

impl Source {
    pub fn scan(&self, on_found: OnFound) -> io::Result<PhoneScan> {
        let found = match self {
            Self::Shared(folder) => scan::scan(folder, on_found)?,
            Self::UsbDebugging(adb, folder) => adb.scan(folder, on_found)?,
        };
        Ok(sort(found))
    }

    /// Reads the file at `path`, relative to the folder.
    pub fn open<'a>(&self, path: &str, cancel: &'a AtomicBool) -> PhoneFile<'a> {
        match self.clone() {
            Self::Shared(folder) => {
                let path = folder.join(path);
                PhoneFile::open(move || fs::File::open(path), cancel)
            }
            Self::UsbDebugging(adb, folder) => {
                let path = adb::join(&folder, path);
                PhoneFile::open(move || adb.read(&path), cancel)
            }
        }
    }

    /// Fails if the folder can no longer be reached.
    pub fn check(&self) -> io::Result<()> {
        match self {
            Self::Shared(folder) => fs::read_dir(folder).map(drop),
            Self::UsbDebugging(adb, folder) => adb.check_folder(folder),
        }
    }

    /// The folder, if it is on this computer.
    pub fn shared(&self) -> Option<&Path> {
        match self {
            Self::Shared(folder) => Some(folder),
            Self::UsbDebugging(..) => None,
        }
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct PhoneScan {
    pub media: Vec<FileEntry>,
    /// Files that are not a supported photo or video type.
    pub ignored: Vec<String>,
    pub problems: Vec<Problem>,
}

/// Separates photos and videos from the rest.
fn sort(found: Scan) -> PhoneScan {
    let mut result = PhoneScan {
        problems: found.problems,
        ..Default::default()
    };
    for file in found.files.into_values() {
        match classify(&file.path) {
            Kind::Media => result.media.push(file),
            Kind::Other => result.ignored.push(file.path),
            Kind::System => {}
        }
    }
    result
}

/// The main storage folder of a phone connected in "File transfer" mode.
pub fn connected_storage() -> Option<PathBuf> {
    let mounts = dirs::runtime_dir()?.join("gvfs");
    let phone = subfolders(&mounts).find(|folder| is_phone(folder))?;
    subfolders(&phone).next()
}

/// The path as the user knows it, without the long address of the phone.
pub fn describe(folder: &Path) -> String {
    let mut parts = folder.components();
    if parts.any(|part| is_phone(part.as_ref())) {
        parts.as_path().display().to_string()
    } else {
        folder.display().to_string()
    }
}

fn is_phone(mount: &Path) -> bool {
    mount
        .file_name()
        .is_some_and(|name| name.to_string_lossy().starts_with("mtp:"))
}

fn subfolders(folder: &Path) -> impl Iterator<Item = PathBuf> {
    fs::read_dir(folder)
        .into_iter()
        .flatten()
        .filter_map(|entry| Some(entry.ok()?.path()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn describes_folders_without_the_phone_address() {
        let phone = "/run/user/1/gvfs/mtp:host=Phone_123/Internal storage/DCIM";
        assert_eq!(describe(Path::new(phone)), "Internal storage/DCIM");
        assert_eq!(describe(Path::new("/mnt/DCIM")), "/mnt/DCIM");
    }

    #[test]
    fn separates_media_from_the_rest() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join(".thumbnails")).unwrap();
        for name in [
            "it's a photo é.jpg",
            "clip.mp4",
            "notes.txt",
            ".trashed-1-a.jpg",
            ".thumbnails/1.jpg",
        ] {
            fs::write(dir.path().join(name), "123").unwrap();
        }
        let found = Source::Shared(dir.path().into()).scan(&mut |_| {}).unwrap();
        let mut media: Vec<_> = found.media.iter().map(|f| f.path.as_str()).collect();
        media.sort();
        assert_eq!(media, ["clip.mp4", "it's a photo é.jpg"]);
        assert_eq!(found.ignored, ["notes.txt"]);
        assert!(found.problems.is_empty());
    }
}
