//! Carries out a backup: checks existing copies, then copies what is missing.

use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, UNIX_EPOCH};

use rustix::fs::{Advice, CWD, RenameFlags, fadvise, renameat_with, syncfs};
use rustix::io::Errno;
use sha2::{Digest, Sha256};

use crate::drive::{self, DriveRules};
use crate::plan::{Different, Pairing, plan};
use crate::records::{Record, Records};
use crate::scan::Scan;
use crate::{FileEntry, Problem};

/// Holds the app's own files inside the backup folder.
const APP_FOLDER: &str = ".photos-backup-tool";
const CHUNK: usize = 1 << 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// Comparing files that are already on the drive with the phone.
    Checking,
    Copying,
}

#[derive(Debug, Clone, Copy)]
pub struct Progress<'a> {
    pub stage: Stage,
    pub file: &'a str,
    /// Files finished in this stage, including any that failed.
    pub files_done: usize,
    pub files_total: usize,
    pub bytes_done: u64,
    pub bytes_total: u64,
}

/// What happened. Only files in `copied` and `already_there` are backed up.
#[derive(Debug, Default)]
pub struct Report {
    /// Copied now, and the copy was read back and matches.
    pub copied: Vec<Pairing>,
    /// Already on the drive, with contents confirmed to match.
    pub already_there: Vec<Pairing>,
    pub failed: Vec<Problem>,
    /// Why the backup ended early, if it did.
    pub stopped: Option<String>,
}

enum Failure {
    /// Only this file is affected.
    File(String),
    /// Nothing more can be done.
    Stop(String),
}

impl From<io::Error> for Failure {
    fn from(error: io::Error) -> Self {
        if error.kind() == io::ErrorKind::StorageFull {
            Failure::Stop("The drive is full".into())
        } else {
            Failure::File(error.to_string())
        }
    }
}

/// Backs up `phone` (found by scanning `phone_root`) into `drive_root`, whose
/// current contents are `drive`.
///
/// Fails if the backup cannot start. Anything that goes wrong afterwards is in
/// the report.
pub fn run(
    phone_root: &Path,
    drive_root: &Path,
    phone: &[FileEntry],
    drive: &Scan,
    rules: DriveRules,
    cancel: &AtomicBool,
    on_progress: &mut dyn FnMut(Progress),
) -> io::Result<Report> {
    let app_folder = drive_root.join(APP_FOLDER);
    // Not create_dir_all: a missing backup folder means the drive is not connected.
    match fs::create_dir(&app_folder) {
        Err(error) if error.kind() != io::ErrorKind::AlreadyExists => return Err(error),
        _ => {}
    }
    let mut backup = Backup {
        phone_root,
        drive_root,
        records: Records::open(&app_folder.join("checked.jsonl"))?,
        cancel,
        report: Report::default(),
    };
    let on_drive: HashMap<&str, &FileEntry> =
        drive.files.iter().map(|f| (f.path.as_str(), f)).collect();

    // A same-sized file with different contents needs a new place, which can
    // change the plan, so repeat until every match has been confirmed.
    let mut different = Different::new();
    let mut confirmed = HashSet::new();
    let mut unreadable = HashSet::new();
    let copy = loop {
        let plan = plan(phone, drive, rules, &different);
        let unchecked: Vec<Pairing> = plan
            .present
            .iter()
            .filter(|p| !confirmed.contains(*p) && !unreadable.contains(*p))
            .cloned()
            .collect();
        if unchecked.is_empty() {
            backup.report.failed.extend(plan.problems);
            backup.report.already_there = plan
                .present
                .into_iter()
                .filter(|p| confirmed.contains(p))
                .collect();
            break plan.copy;
        }
        let (known, unknown): (Vec<_>, Vec<_>) = unchecked.into_iter().partition(|p| {
            // Names can differ by case, and then they are simply checked again.
            on_drive
                .get(p.destination.as_str())
                .is_some_and(|file| backup.records.is_verified(&p.source, file))
        });
        confirmed.extend(known);
        let finished = backup.each(
            Stage::Checking,
            unknown,
            on_progress,
            |backup, pairing, tick| {
                if backup.compare(&pairing, tick)? {
                    confirmed.insert(pairing);
                } else {
                    different.insert((pairing.source.path, pairing.destination));
                }
                Ok(())
            },
            |pairing| {
                unreadable.insert(pairing);
            },
        );
        if !finished {
            backup.report.already_there = plan
                .present
                .into_iter()
                .filter(|p| confirmed.contains(p))
                .collect();
            return Ok(backup.report);
        }
    };

    let needed: u64 = copy.iter().map(|p| p.source.size).sum();
    let free = drive::free_space(drive_root)?;
    if needed > free {
        backup.report.stopped = Some(format!(
            "Not enough space on the drive: {needed} bytes needed, {free} bytes free"
        ));
        return Ok(backup.report);
    }
    let partial = app_folder.join("partial");
    backup.each(
        Stage::Copying,
        copy,
        on_progress,
        |backup, pairing, tick| {
            let result = backup.copy(&pairing, &partial, tick);
            if result.is_err() {
                let _ = fs::remove_file(&partial);
            }
            result?;
            backup.report.copied.push(pairing);
            Ok(())
        },
        |_| {},
    );
    // Contents are already saved; this also saves the new names.
    if let Err(error) = File::open(drive_root).and_then(|root| Ok(syncfs(root)?)) {
        backup
            .report
            .stopped
            .get_or_insert(format!("The drive did not finish saving: {error}"));
    }
    Ok(backup.report)
}

struct Backup<'a> {
    phone_root: &'a Path,
    drive_root: &'a Path,
    records: Records,
    cancel: &'a AtomicBool,
    report: Report,
}

/// Called with the number of bytes just read, to show progress.
type Tick<'a> = &'a mut dyn FnMut(u64);

impl Backup<'_> {
    /// Runs `action` on each file, reporting progress and collecting failures.
    /// Returns false if the backup has to stop.
    fn each(
        &mut self,
        stage: Stage,
        items: Vec<Pairing>,
        on_progress: &mut dyn FnMut(Progress),
        mut action: impl FnMut(&mut Self, Pairing, Tick) -> Result<(), Failure>,
        mut on_failure: impl FnMut(Pairing),
    ) -> bool {
        let files_total = items.len();
        let bytes_total = items.iter().map(|p| p.source.size).sum();
        let mut bytes_before = 0;
        for (files_done, item) in items.into_iter().enumerate() {
            if self.cancel.load(Ordering::Relaxed) {
                self.report.stopped = Some("Cancelled".into());
                return false;
            }
            let file = item.source.path.clone();
            let size = item.source.size;
            let mut read = 0;
            let show = |done: u64, files_done: usize, on_progress: &mut dyn FnMut(Progress)| {
                on_progress(Progress {
                    stage,
                    file: &file,
                    files_done,
                    files_total,
                    bytes_done: bytes_before + done.min(size),
                    bytes_total,
                });
            };
            show(0, files_done, on_progress);
            let result = action(self, item.clone(), &mut |bytes| {
                read += bytes;
                show(read, files_done, on_progress);
            });
            show(size, files_done + 1, on_progress);

            bytes_before += size;

            let reason = match result {
                Ok(()) => continue,
                Err(Failure::File(reason)) => reason,
                Err(Failure::Stop(reason)) => {
                    self.report.stopped = Some(reason);
                    return false;
                }
            };
            self.report.failed.push(Problem { path: file, reason });
            on_failure(item);
            for (root, name) in [(self.phone_root, "phone"), (self.drive_root, "drive")] {
                if fs::read_dir(root).is_err() {
                    self.report.stopped = Some(format!("The {name} was disconnected"));
                    return false;
                }
            }
        }
        true
    }

    /// Whether the phone file and its existing copy have the same contents.
    fn compare(&mut self, pairing: &Pairing, tick: Tick) -> Result<bool, Failure> {
        let destination = self.drive_root.join(&pairing.destination);
        let source = File::open(self.phone_root.join(&pairing.source.path))?;
        let expected = self.read(source, pairing.source.size, tick, |_| Ok(()))?;
        let found = self.read(
            File::open(&destination)?,
            pairing.source.size,
            &mut |_| {},
            |_| Ok(()),
        )?;
        if expected != found {
            return Ok(false);
        }
        self.record(pairing, expected, &destination)?;
        Ok(true)
    }

    /// Copies to `partial`, reads it back, then moves it into place.
    fn copy(&mut self, pairing: &Pairing, partial: &Path, tick: Tick) -> Result<(), Failure> {
        let size = pairing.source.size;
        let source = File::open(self.phone_root.join(&pairing.source.path))?;
        let mut output = File::create(partial)?;
        let expected = self.read(source, size, tick, |data| output.write_all(data))?;
        let modified = Duration::from_secs(pairing.source.modified.max(0) as u64);
        output.set_modified(UNIX_EPOCH + modified)?;
        output.sync_all()?;
        // Forget the copy held in memory, so that the check reads the drive.
        // Failing to do so only makes the check weaker.
        let _ = fadvise(&output, 0, None, Advice::DontNeed);
        drop(output);

        let found = self.read(File::open(partial)?, size, &mut |_| {}, |_| Ok(()))?;
        if expected != found {
            return Err(Failure::File("The copy did not match the original".into()));
        }
        let destination = self.drive_root.join(&pairing.destination);
        if let Some(folder) = destination.parent() {
            fs::create_dir_all(folder)?;
        }
        rename_without_replacing(partial, &destination)?;
        self.record(pairing, expected, &destination)
    }

    /// Reads a whole file and returns its checksum.
    fn read(
        &self,
        mut file: File,
        expected_size: u64,
        tick: Tick,
        mut each_chunk: impl FnMut(&[u8]) -> io::Result<()>,
    ) -> Result<String, Failure> {
        let mut hasher = Sha256::new();
        let mut buffer = vec![0; CHUNK];
        let mut total = 0;
        loop {
            if self.cancel.load(Ordering::Relaxed) {
                return Err(Failure::Stop("Cancelled".into()));
            }
            let count = match file.read(&mut buffer) {
                Ok(0) => break,
                Ok(count) => count,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(error.into()),
            };
            hasher.update(&buffer[..count]);
            each_chunk(&buffer[..count])?;
            total += count as u64;
            tick(count as u64);
        }
        if total != expected_size {
            return Err(Failure::File(
                "The file changed, or could not be read completely".into(),
            ));
        }
        Ok(hasher
            .finalize()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect())
    }

    fn record(&mut self, pairing: &Pairing, sha256: String, path: &Path) -> Result<(), Failure> {
        // Read the date back, as some drives round it.
        let modified = fs::metadata(path)?.modified()?;
        self.records.add(Record {
            source: pairing.source.path.clone(),
            destination: pairing.destination.clone(),
            size: pairing.source.size,
            source_modified: pairing.source.modified,
            destination_modified: crate::scan::seconds(modified),
            sha256,
        })?;
        Ok(())
    }
}

fn rename_without_replacing(from: &Path, to: &Path) -> io::Result<()> {
    match renameat_with(CWD, from, CWD, to, RenameFlags::NOREPLACE) {
        // Some drive formats do not support this, so check first instead.
        Err(Errno::INVAL | Errno::NOSYS | Errno::OPNOTSUPP) => match fs::symlink_metadata(to) {
            Ok(_) => Err(io::ErrorKind::AlreadyExists.into()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => fs::rename(from, to),
            Err(error) => Err(error),
        },
        result => Ok(result?),
    }
}
