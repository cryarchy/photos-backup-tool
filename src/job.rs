//! One backup, from choosing the folders to the final report.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use crate::backup::{self, Report};
use crate::drive::{self, DriveRules};
use crate::phone::{self, PhoneScan};
use crate::plan::{Different, plan};
use crate::progress::OnProgress;
use crate::scan::{self, Scan};
use crate::{Problem, total_size};

/// The two folders and what was found in them.
#[derive(Debug)]
pub struct Job {
    pub(crate) phone_root: PathBuf,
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
    /// Looks through both folders without changing them. The error is worded
    /// for the user.
    pub fn prepare(phone_folder: &Path, backup_folder: &Path) -> Result<Self, String> {
        let phone_root = open_folder(phone_folder, "phone")?;
        let drive_root = open_folder(backup_folder, "backup")?;
        require_separate(&phone_root, &drive_root)?;
        Ok(Self {
            phone: phone::scan(&phone_root).map_err(|e| unreadable("phone", &e))?,
            drive: scan::scan(&drive_root).map_err(|e| unreadable("backup", &e))?,
            rules: drive::rules(&drive_root).map_err(|e| unreadable("backup", &e))?,
            free_space: drive::free_space(&drive_root).map_err(|e| unreadable("backup", &e))?,
            phone_root,
            drive_root,
        })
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

fn open_folder(folder: &Path, name: &str) -> Result<PathBuf, String> {
    match folder.canonicalize() {
        Ok(folder) if folder.is_dir() => Ok(folder),
        Ok(_) => Err(format!("The {name} folder is not a folder")),
        Err(_) => Err(format!(
            "The {name} folder could not be found. Check that everything is connected"
        )),
    }
}

/// A backup folder inside the phone folder, or the reverse, would copy itself.
fn require_separate(phone: &Path, backup: &Path) -> Result<(), String> {
    if phone.starts_with(backup) || backup.starts_with(phone) {
        return Err("The phone folder and backup folder must not be inside each other".into());
    }
    Ok(())
}

fn unreadable(name: &str, error: &io::Error) -> String {
    format!("The {name} folder could not be read: {error}")
}
