//! One backup, from choosing the folders to the final report.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use crate::adb::Adb;
use crate::backup::{self, Report};
use crate::drive::{self, DriveRules};
use crate::failure::Stopped;
use crate::patience::{SignOfLife, supervise};
use crate::phone::{PhoneFolder, PhoneScan, Source};
use crate::plan::{Different, plan};
use crate::progress::{Device, OnProgress, Search};
use crate::scan::{self, OnFound, Scan};
use crate::{Problem, total_size};

/// Phones can take minutes to answer for a folder with thousands of files. The
/// user can cancel sooner.
const LIMIT: Duration = Duration::from_secs(15 * 60);

/// The two folders and what was found in them.
#[derive(Debug)]
pub struct Job {
    pub(crate) source: Source,
    pub(crate) drive_root: PathBuf,
    pub(crate) phone: PhoneScan,
    pub(crate) drive: Scan,
    pub(crate) rules: DriveRules,
    free_space: u64,
}

/// What a backup would do.
#[derive(Debug, Clone, PartialEq)]
pub struct Preview {
    pub files_to_copy: usize,
    pub bytes_to_copy: u64,
    /// Files with a same-sized copy on the drive.
    pub files_on_drive: usize,
    pub free_space: u64,
    /// Files that are not a supported photo or video type.
    pub ignored: Vec<String>,
    pub problems: Vec<Problem>,
}

impl Preview {
    pub fn fits(&self) -> bool {
        self.bytes_to_copy <= self.free_space
    }
}

impl Job {
    /// Looks through both folders without changing them. Set `cancel` from another thread to
    /// stop. The error is worded for the user.
    pub fn prepare(
        phone_folder: impl Into<PhoneFolder>,
        backup_folder: &Path,
        cancel: &AtomicBool,
        mut on_search: impl FnMut(Search),
    ) -> Result<Self, String> {
        let source = open_phone(phone_folder.into(), cancel)?;
        let drive_root = open_folder(backup_folder, "drive", cancel)?;
        if let Some(phone_root) = source.shared() {
            require_separate(phone_root, &drive_root)?;
        }
        let root = drive_root.clone();
        let drive = look_through(Device::Drive, cancel, &mut on_search, move |on_found| {
            scan::scan(&root, on_found)
        })?;
        let phone_source = source.clone();
        let phone = look_through(Device::Phone, cancel, &mut on_search, move |on_found| {
            phone_source.scan(on_found)
        })?;
        Ok(Self {
            phone,
            drive,
            rules: drive::rules(&drive_root).map_err(|e| unreadable("drive", &e))?,
            free_space: drive::free_space(&drive_root).map_err(|e| unreadable("drive", &e))?,
            source,
            drive_root,
        })
    }

    /// Whether the phone is reached by USB debugging, which the user may want
    /// to turn off afterwards.
    pub fn uses_usb_debugging(&self) -> bool {
        matches!(self.source, Source::UsbDebugging(..))
    }

    pub fn preview(&self) -> Preview {
        let plan = plan(
            &self.phone.media,
            &self.drive,
            self.rules,
            &Different::new(),
        );
        Preview {
            files_to_copy: plan.copy.len(),
            bytes_to_copy: total_size(&plan.copy),
            files_on_drive: plan.present.len(),
            free_space: self.free_space,
            ignored: self.phone.ignored.clone(),
            problems: [self.phone.problems.clone(), plan.problems].concat(),
        }
    }

    /// Carries out the backup. Set `cancel` from another thread to stop it.
    ///
    /// Parts of the phone that could not be looked through count as failed, so
    /// that a report without failures means that everything was backed up.
    pub fn run(&self, cancel: &AtomicBool, on_progress: OnProgress) -> io::Result<Report> {
        let mut report = backup::run(self, cancel, on_progress)?;
        report.failed.extend(self.phone.problems.clone());
        Ok(report)
    }
}

fn open_folder(folder: &Path, device: &str, cancel: &AtomicBool) -> Result<PathBuf, String> {
    let folder = folder.to_owned();
    ask(
        device,
        cancel,
        |()| {},
        move |_| {
            let folder = folder.canonicalize()?;
            fs::read_dir(&folder)?;
            Ok(folder)
        },
    )?
    .map_err(|_| {
        format!("The {device} folder could not be opened. Check that everything is connected")
    })
}

fn open_phone(folder: PhoneFolder, cancel: &AtomicBool) -> Result<Source, String> {
    let folder = match folder {
        PhoneFolder::Shared(folder) => {
            return Ok(Source::Shared(open_folder(&folder, "phone", cancel)?));
        }
        PhoneFolder::UsbDebugging(folder) => folder,
    };
    let adb = ask("phone", cancel, |()| {}, |_| Ok(Adb::connect()))?.expect("never fails")?;
    let found = adb.clone();
    ask(
        "phone",
        cancel,
        |()| {},
        move |_| found.check_folder(&folder).map(|()| folder),
    )?
    .map(|folder| Source::UsbDebugging(adb, folder))
    .map_err(|_| "The phone folder could not be opened. Check that it still exists".into())
}

/// Lists a folder with `scan`, reporting everything that it finds.
fn look_through<T: Send + 'static>(
    device: Device,
    cancel: &AtomicBool,
    on_search: impl FnMut(Search),
    scan: impl FnOnce(OnFound) -> io::Result<T> + Send + 'static,
) -> Result<T, String> {
    ask(device.name(), cancel, on_search, move |life| {
        scan(&mut |found| {
            life.show(Search {
                device,
                folder: found.folder.into(),
                files: found.files,
            });
        })
    })?
    .map_err(|error| unreadable(device.name(), &error))
}

/// Does `work` that depends on a device, without waiting forever.
fn ask<S: Send + 'static, T: Send + 'static>(
    device: &str,
    cancel: &AtomicBool,
    on_sign: impl FnMut(S),
    work: impl FnOnce(&SignOfLife<S, io::Result<T>>) -> io::Result<T> + Send + 'static,
) -> Result<io::Result<T>, String> {
    supervise(LIMIT, cancel, on_sign, work).map_err(|reason| Stopped::waiting_for(device, reason).0)
}

/// A backup folder inside the phone folder, or the reverse, would copy itself.
fn require_separate(phone: &Path, backup: &Path) -> Result<(), String> {
    if phone.starts_with(backup) || backup.starts_with(phone) {
        return Err("The phone folder and backup folder must not be inside each other".into());
    }
    Ok(())
}

fn unreadable(device: &str, error: &io::Error) -> String {
    format!("The {device} folder could not be read: {error}")
}
