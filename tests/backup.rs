use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, UNIX_EPOCH};

use photos_backup_tool::backup::{self, Progress, Report, Stage};
use photos_backup_tool::drive::DriveRules;
use photos_backup_tool::{phone, scan};
use tempfile::TempDir;

struct Setup {
    phone: TempDir,
    drive: TempDir,
}

impl Setup {
    fn new(phone: &[(&str, &str)], drive: &[(&str, &str)]) -> Self {
        let setup = Self {
            phone: tempfile::tempdir().unwrap(),
            drive: tempfile::tempdir().unwrap(),
        };
        for (root, files) in [(&setup.phone, phone), (&setup.drive, drive)] {
            for (path, contents) in files {
                write(root.path(), path, contents);
            }
        }
        setup
    }

    fn run(&self) -> Report {
        self.run_with(&AtomicBool::new(false), &mut |_| {})
    }

    fn run_with(&self, cancel: &AtomicBool, progress: &mut dyn FnMut(Progress)) -> Report {
        let found = phone::scan(self.phone.path()).unwrap();
        let drive = scan::scan(self.drive.path()).unwrap();
        backup::run(
            self.phone.path(),
            self.drive.path(),
            &found.media,
            &drive,
            DriveRules::default(),
            cancel,
            progress,
        )
        .unwrap()
    }

    fn on_drive(&self, path: &str) -> String {
        fs::read_to_string(self.drive.path().join(path)).unwrap()
    }

    /// Photos on the drive, leaving out the app's own files.
    fn drive_files(&self) -> Vec<String> {
        let mut files: Vec<_> = scan::scan(self.drive.path())
            .unwrap()
            .files
            .into_iter()
            .map(|f| f.path)
            .filter(|p| p != ".photos-backup-tool/checked.jsonl")
            .collect();
        files.sort();
        files
    }
}

fn write(root: &Path, path: &str, contents: &str) {
    let path = root.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, contents).unwrap();
    let time = UNIX_EPOCH + Duration::from_secs(1_600_000_000);
    fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(time)
        .unwrap();
}

/// Counts the files that had to be compared with the phone.
fn count_checked(setup: &Setup) -> (Report, usize) {
    let mut checked = 0;
    let report = setup.run_with(&AtomicBool::new(false), &mut |p| {
        if p.stage == Stage::Checking {
            checked = checked.max(p.files_total);
        }
    });
    (report, checked)
}

#[test]
fn copies_new_files_and_keeps_old_ones() {
    let setup = Setup::new(
        &[("Camera/a.jpg", "aaa"), ("b.mp4", ""), ("notes.txt", "x")],
        &[("deleted from phone.jpg", "old")],
    );
    let report = setup.run();
    assert_eq!(report.copied.len(), 2);
    assert!(report.failed.is_empty() && report.stopped.is_none());
    assert_eq!(
        setup.drive_files(),
        ["Camera/a.jpg", "b.mp4", "deleted from phone.jpg"]
    );
    assert_eq!(setup.on_drive("Camera/a.jpg"), "aaa");
    let modified = fs::metadata(setup.drive.path().join("Camera/a.jpg"))
        .unwrap()
        .modified()
        .unwrap();
    assert_eq!(modified, UNIX_EPOCH + Duration::from_secs(1_600_000_000));
}

#[test]
fn a_second_run_neither_copies_nor_rereads() {
    let setup = Setup::new(&[("a.jpg", "aaa"), ("b.jpg", "bbb")], &[]);
    setup.run();
    let (report, checked) = count_checked(&setup);
    assert_eq!((report.copied.len(), report.already_there.len()), (0, 2));
    assert_eq!(checked, 0);
}

#[test]
fn existing_copies_are_checked_once() {
    let setup = Setup::new(&[("a.jpg", "aaa")], &[("a.jpg", "aaa")]);
    let (report, checked) = count_checked(&setup);
    assert_eq!((report.already_there.len(), checked), (1, 1));
    assert_eq!(count_checked(&setup).1, 0);
}

#[test]
fn same_size_but_different_contents_keeps_both() {
    let setup = Setup::new(
        &[("a.jpg", "new")],
        &[("a.jpg", "old"), ("a (2).jpg", "two")],
    );
    let report = setup.run();
    assert_eq!(report.copied[0].destination, "a (3).jpg");
    assert!(report.already_there.is_empty());
    assert_eq!(setup.on_drive("a.jpg"), "old");
    assert_eq!(setup.on_drive("a (2).jpg"), "two");
    assert_eq!(setup.on_drive("a (3).jpg"), "new");

    let report = setup.run();
    assert_eq!((report.copied.len(), report.already_there.len()), (0, 1));
}

#[test]
fn a_copy_that_changed_later_is_not_trusted() {
    let setup = Setup::new(&[("a.jpg", "aaa")], &[]);
    setup.run();
    fs::write(setup.drive.path().join("a.jpg"), "bad").unwrap();
    let report = setup.run();
    assert_eq!(report.copied[0].destination, "a (2).jpg");
    assert_eq!(setup.on_drive("a.jpg"), "bad");
}

#[test]
fn one_bad_file_does_not_stop_the_rest() {
    let setup = Setup::new(&[("a.jpg", "aaa"), ("b.jpg", "bbb")], &[]);
    let bad = setup.phone.path().join("a.jpg");
    fs::set_permissions(&bad, fs::Permissions::from_mode(0o000)).unwrap();
    let report = setup.run();
    assert_eq!(report.failed.len(), 1);
    assert_eq!(report.failed[0].path, "a.jpg");
    assert_eq!(report.copied.len(), 1);
    assert!(report.stopped.is_none());
    assert_eq!(setup.drive_files(), ["b.jpg"]);
}

#[test]
fn never_replaces_a_file_that_appears_during_the_backup() {
    let setup = Setup::new(&[("a.jpg", "phone")], &[]);
    let target = setup.drive.path().join("a.jpg");
    let report = setup.run_with(&AtomicBool::new(false), &mut |_| {
        fs::write(&target, "someone else's").unwrap();
    });
    assert_eq!(report.failed.len(), 1);
    assert!(report.copied.is_empty());
    assert_eq!(setup.drive_files(), ["a.jpg"]);
    assert_eq!(setup.on_drive("a.jpg"), "someone else's");
}

#[test]
fn cancelling_part_way_leaves_no_partial_file_and_can_resume() {
    let big = "x".repeat(3 << 20);
    let setup = Setup::new(&[("a.jpg", "aaa"), ("b.mp4", &big), ("c.jpg", "ccc")], &[]);
    let cancel = AtomicBool::new(false);
    let report = setup.run_with(&cancel, &mut |p| {
        if p.file == "b.mp4" && p.bytes_done > 1 << 20 {
            cancel.store(true, Ordering::Relaxed);
        }
    });
    assert_eq!(report.stopped.as_deref(), Some("Cancelled"));
    assert_eq!(report.copied.len(), 1);
    assert_eq!(setup.drive_files(), ["a.jpg"]);

    let report = setup.run();
    assert_eq!((report.copied.len(), report.already_there.len()), (2, 1));
    assert_eq!(setup.on_drive("b.mp4"), big);
}

#[test]
fn stops_when_the_phone_disappears() {
    let setup = Setup::new(&[("a.jpg", "aaa"), ("b.jpg", "bbb"), ("c.jpg", "ccc")], &[]);
    let report = setup.run_with(&AtomicBool::new(false), &mut |p| {
        if p.file == "b.jpg" && p.files_done == 1 {
            let _ = fs::remove_dir_all(setup.phone.path());
        }
    });
    assert_eq!(
        report.stopped.as_deref(),
        Some("The phone was disconnected")
    );
    assert_eq!(report.copied.len(), 1);
}

#[test]
fn refuses_a_missing_backup_folder_or_a_second_backup() {
    let setup = Setup::new(&[("a.jpg", "aaa")], &[]);
    let start = |drive: &Path| {
        backup::run(
            setup.phone.path(),
            drive,
            &[],
            &Default::default(),
            DriveRules::default(),
            &AtomicBool::new(false),
            &mut |_| {},
        )
    };
    assert!(start(&setup.drive.path().join("not connected")).is_err());

    let mut second = None;
    setup.run_with(&AtomicBool::new(false), &mut |_| {
        second.get_or_insert_with(|| start(setup.drive.path()).is_err());
    });
    assert_eq!(second, Some(true));
}

#[test]
fn progress_reaches_the_total() {
    let setup = Setup::new(&[("a.jpg", "aaa"), ("b.jpg", "bbbbb")], &[]);
    let mut seen = Vec::new();
    setup.run_with(&AtomicBool::new(false), &mut |p| {
        seen.push((p.files_done, p.bytes_done));
        assert_eq!((p.files_total, p.bytes_total), (2, 8));
    });
    assert!(seen.is_sorted());
    assert_eq!(seen.last(), Some(&(2, 8)));
}
