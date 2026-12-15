//! Carries out a backup: confirms existing copies, then copies what is missing.

use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use crate::app_folder::AppFolder;
use crate::checksum::{self, OnRead};
use crate::failure::{Failure, Stopped};
use crate::job::Job;
use crate::patience::supervise;
use crate::phone_file::PhoneFile;
use crate::plan::{Different, Plan, plan};
use crate::progress::{OnProgress, Stage, Tracker};
use crate::records::{Record, Records};
use crate::{Pairing, Problem, copier, drive, format, platform, total_size};

/// How long a device may take to show that it is still there.
const CONNECTION_LIMIT: Duration = Duration::from_secs(30);

/// What happened. Only files in `copied` and `already_there` are backed up.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Report {
    /// Copied now, and the copy was read back and matches.
    pub copied: Vec<Pairing>,
    /// Already on the drive, with contents confirmed to match.
    pub already_there: Vec<Pairing>,
    pub failed: Vec<Problem>,
    /// Why the backup ended early, if it did.
    pub stopped: Option<String>,
}

/// Fails if the backup cannot start. Anything that goes wrong afterwards is in
/// the report.
pub(crate) fn run(job: &Job, cancel: &AtomicBool, on_progress: OnProgress) -> io::Result<Report> {
    let mut backup = Backup::start(job, cancel)?;
    let result = backup.perform(on_progress);
    let saved = backup.save_names();
    backup.report.stopped = result.and(saved).err().map(|Stopped(reason)| reason);
    Ok(backup.report)
}

struct Backup<'a> {
    job: &'a Job,
    folder: AppFolder,
    records: Records,
    cancel: &'a AtomicBool,
    report: Report,
}

impl<'a> Backup<'a> {
    fn start(job: &'a Job, cancel: &'a AtomicBool) -> io::Result<Self> {
        let folder = AppFolder::open(&job.drive_root)?;
        let records = Records::open(&folder.records())?;
        Ok(Self {
            job,
            folder,
            records,
            cancel,
            report: Report::default(),
        })
    }

    fn perform(&mut self, on_progress: OnProgress) -> Result<(), Stopped> {
        let missing = self.confirm_existing(on_progress)?;
        self.require_space(total_size(&missing))?;
        self.copy_missing(missing, on_progress)
    }

    /// Confirms the copies that are already on the drive, and returns the files
    /// that still have to be copied.
    ///
    /// A same-sized file with different contents needs a new place, which can
    /// change the plan, so this repeats until every match has been looked at.
    fn confirm_existing(&mut self, on_progress: OnProgress) -> Result<Vec<Pairing>, Stopped> {
        let mut findings = Findings::default();
        loop {
            let job = self.job;
            let plan = plan(&job.phone.media, &job.drive, job.rules, &findings.different);
            let unchecked = findings.unchecked(&plan);
            let settled = unchecked.is_empty();
            let result = self.check(unchecked, &mut findings, on_progress);
            self.report.already_there = findings.confirmed(&plan);
            result?;
            if settled {
                self.report.failed.extend(plan.problems);
                return Ok(plan.copy);
            }
        }
    }

    fn check(
        &mut self,
        unchecked: Vec<Pairing>,
        findings: &mut Findings,
        on_progress: OnProgress,
    ) -> Result<(), Stopped> {
        let (known, unknown) = unchecked
            .into_iter()
            .partition(|pairing| self.was_verified(pairing));
        findings.same.extend::<Vec<_>>(known);
        self.for_each(
            Stage::Checking,
            unknown,
            on_progress,
            |backup, pairing, on_read| {
                let result = backup.compare(&pairing, on_read);
                findings.add(pairing, &result);
                result.map(drop)
            },
        )
    }

    fn copy_missing(
        &mut self,
        missing: Vec<Pairing>,
        on_progress: OnProgress,
    ) -> Result<(), Stopped> {
        self.for_each(
            Stage::Copying,
            missing,
            on_progress,
            |backup, pairing, on_read| {
                backup.copy(&pairing, on_read)?;
                backup.report.copied.push(pairing);
                Ok(())
            },
        )
    }

    /// Runs `action` on each file, reporting progress. A file that fails is
    /// added to the report and does not stop the rest.
    fn for_each(
        &mut self,
        stage: Stage,
        items: Vec<Pairing>,
        on_progress: OnProgress,
        mut action: impl FnMut(&mut Self, Pairing, OnRead) -> Result<(), Failure>,
    ) -> Result<(), Stopped> {
        let mut tracker = Tracker::new(stage, &items, on_progress);
        for item in items {
            self.require_not_cancelled()?;
            let file = item.source.path.clone();
            tracker.start(&item.source);
            let result = action(self, item, &mut |bytes| tracker.advance(bytes));
            match result {
                Ok(()) => {}
                Err(Failure::Stop(stopped)) => return Err(stopped),
                Err(Failure::File(reason)) => {
                    self.report.failed.push(Problem::new(file, reason));
                    self.require_connected()?;
                }
            }
            tracker.finish();
        }
        Ok(())
    }

    /// Whether the phone file and its existing copy have the same contents.
    fn compare(&mut self, pairing: &Pairing, on_read: OnRead) -> Result<bool, Failure> {
        let size = pairing.source.size;
        let original = checksum::of_stream(self.source(pairing), size, self.cancel, |chunk| {
            on_read(chunk.len() as u64);
            Ok(())
        })?;
        let existing =
            checksum::of_file(&self.destination(pairing), size, self.cancel, &mut |_| {})?;
        let same = original == existing;
        if same {
            self.remember(pairing, original)?;
        }
        Ok(same)
    }

    fn copy(&mut self, pairing: &Pairing, on_read: OnRead) -> Result<(), Failure> {
        let checksum = copier::copy(
            self.source(pairing),
            &pairing.source,
            &self.folder.partial(),
            &self.destination(pairing),
            self.cancel,
            on_read,
        )?;
        self.remember(pairing, checksum)
    }

    fn remember(&mut self, pairing: &Pairing, sha256: String) -> Result<(), Failure> {
        // Read the date back, as some drives round it.
        let modified = fs::metadata(self.destination(pairing))?.modified()?;
        self.records.add(Record::new(pairing, modified, sha256))?;
        Ok(())
    }

    fn was_verified(&self, pairing: &Pairing) -> bool {
        // Names can differ by case, and then they are simply checked again.
        self.job
            .drive
            .file(&pairing.destination)
            .is_some_and(|copy| self.records.is_verified(&pairing.source, copy))
    }

    fn require_not_cancelled(&self) -> Result<(), Stopped> {
        if self.cancel.load(Ordering::Relaxed) {
            return Err(Stopped::cancelled());
        }
        Ok(())
    }

    fn require_connected(&self) -> Result<(), Stopped> {
        let source = self.job.source.clone();
        let drive = self.job.drive_root.clone();
        let checks: [(Check, &str); 2] = [
            (Box::new(move || source.check()), "phone"),
            (Box::new(move || fs::read_dir(drive).map(drop)), "drive"),
        ];
        for (check, device) in checks {
            supervise(CONNECTION_LIMIT, self.cancel, |()| {}, move |_| check())
                .map_err(|reason| Stopped::waiting_for(device, reason))?
                .map_err(|_| Stopped(format!("The {device} was disconnected")))?;
        }
        Ok(())
    }

    fn require_space(&self, needed: u64) -> Result<(), Stopped> {
        let free = drive::free_space(&self.job.drive_root)
            .map_err(|error| Stopped(format!("The drive could not be read: {error}")))?;
        if needed > free {
            return Err(Stopped(format!(
                "There is not enough space on the drive: {} needed, {} free",
                format::size(needed),
                format::size(free)
            )));
        }
        Ok(())
    }

    /// Contents are saved as each file is copied; this also saves the new names.
    fn save_names(&self) -> Result<(), Stopped> {
        platform::save_names(&self.job.drive_root)
            .map_err(|error| Stopped(format!("The drive did not finish saving: {error}")))
    }

    fn source(&self, pairing: &Pairing) -> PhoneFile<'a> {
        self.job.source.open(&pairing.source.path, self.cancel)
    }

    fn destination(&self, pairing: &Pairing) -> PathBuf {
        self.job.drive_root.join(&pairing.destination)
    }
}

/// Fails if a device can no longer be reached.
type Check = Box<dyn FnOnce() -> io::Result<()> + Send>;

/// What was learned about the same-sized files already on the drive.
#[derive(Default)]
struct Findings {
    same: HashSet<Pairing>,
    different: Different,
    unreadable: HashSet<Pairing>,
}

impl Findings {
    fn add(&mut self, pairing: Pairing, result: &Result<bool, Failure>) {
        match result {
            Ok(true) => {
                self.same.insert(pairing);
            }
            Ok(false) => {
                self.different.insert(pairing);
            }
            Err(_) => {
                self.unreadable.insert(pairing);
            }
        }
    }

    fn unchecked(&self, plan: &Plan) -> Vec<Pairing> {
        pick(&plan.present, |pairing| {
            !self.same.contains(pairing) && !self.unreadable.contains(pairing)
        })
    }

    fn confirmed(&self, plan: &Plan) -> Vec<Pairing> {
        pick(&plan.present, |pairing| self.same.contains(pairing))
    }
}

fn pick(pairings: &[Pairing], wanted: impl Fn(&Pairing) -> bool) -> Vec<Pairing> {
    pairings.iter().filter(|p| wanted(p)).cloned().collect()
}
