use std::fs;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, UNIX_EPOCH};

use photos_backup_tool::backup::Report;
use photos_backup_tool::job::Job;
#[cfg(unix)]
use photos_backup_tool::phone::PhoneFolder;
use photos_backup_tool::progress::{Device, Progress, Search, Stage};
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
        self.job().run(cancel, progress).unwrap()
    }

    fn job(&self) -> Job {
        Job::prepare(
            self.phone.path(),
            self.drive.path(),
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap()
    }

    fn on_drive(&self, path: &str) -> String {
        fs::read_to_string(self.drive.path().join(path)).unwrap()
    }

    /// Photos on the drive, leaving out the app's own files.
    fn drive_files(&self) -> Vec<String> {
        let mut files = list(self.drive.path(), self.drive.path());
        files.retain(|path| path != ".photos-backup-tool/checked.jsonl");
        files.sort();
        files
    }
}

fn list(root: &Path, folder: &Path) -> Vec<String> {
    fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .flat_map(|path| {
            if path.is_dir() {
                list(root, &path)
            } else {
                let path = path.strip_prefix(root).unwrap().to_str().unwrap();
                vec![path.replace(std::path::MAIN_SEPARATOR, "/")]
            }
        })
        .collect()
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

#[cfg(unix)]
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
    assert_eq!(report.stopped.as_deref(), Some("The backup was cancelled"));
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
fn refuses_unusable_folders() {
    let setup = Setup::new(&[("Camera/a.jpg", "aaa")], &[]);
    let phone = setup.phone.path();
    for (from, to) in [
        (phone, setup.drive.path().join("not connected").as_path()),
        (phone, phone),
        (phone, &phone.join("Camera")),
        (&phone.join("Camera"), phone),
        (&phone.join("Camera/a.jpg"), setup.drive.path()),
    ] {
        assert!(
            Job::prepare(from, to, &AtomicBool::new(false), |_| {}).is_err(),
            "{from:?} {to:?}"
        );
    }
}

#[test]
fn a_drive_removed_after_the_preview_is_an_error() {
    let setup = Setup::new(&[("a.jpg", "aaa")], &[]);
    let job = setup.job();
    fs::remove_dir(setup.drive.path()).unwrap();
    assert!(job.run(&AtomicBool::new(false), &mut |_| {}).is_err());
    assert!(!setup.drive.path().exists());
}

#[test]
fn refuses_a_second_backup_to_the_same_folder() {
    let setup = Setup::new(&[("a.jpg", "aaa")], &[]);
    let second_job = setup.job();
    let mut second = None;
    setup.run_with(&AtomicBool::new(false), &mut |_| {
        second.get_or_insert_with(|| {
            second_job
                .run(&AtomicBool::new(false), &mut |_| {})
                .is_err()
        });
    });
    assert_eq!(second, Some(true));
}

#[test]
fn preview_describes_the_backup_without_changing_anything() {
    let setup = Setup::new(
        &[("a.jpg", "aaa"), ("b.jpg", "bb"), ("notes.txt", "x")],
        &[("a.jpg", "aaa")],
    );
    let preview = setup.job().preview();
    assert_eq!((preview.files_to_copy, preview.bytes_to_copy), (1, 2));
    assert_eq!(preview.files_on_drive, 1);
    assert_eq!(preview.ignored, ["notes.txt"]);
    assert!(preview.fits() && preview.problems.is_empty());
    assert_eq!(setup.drive_files(), ["a.jpg"]);
}

#[cfg(unix)]
#[test]
fn unreadable_phone_folders_count_as_failures() {
    let setup = Setup::new(&[("a.jpg", "aaa"), ("locked/b.jpg", "bbb")], &[]);
    let locked = setup.phone.path().join("locked");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    let report = setup.run();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(report.copied.len(), 1);
    assert_eq!(report.failed.len(), 1);
    assert_eq!(report.failed[0].path, "locked");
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

#[test]
fn searching_reports_each_folder_and_can_be_cancelled() {
    let setup = Setup::new(
        &[("a.jpg", "aaa"), ("Camera/b.jpg", "bb")],
        &[("old.jpg", "o")],
    );
    let prepare = |cancel: bool, on_search: &mut dyn FnMut(Search)| {
        let cancel = AtomicBool::new(cancel);
        Job::prepare(setup.phone.path(), setup.drive.path(), &cancel, on_search)
    };
    let mut seen = Vec::new();
    assert!(prepare(false, &mut |search| seen.push(search)).is_ok());
    let search = |device, folder: &str, files| Search {
        device,
        folder: folder.into(),
        files,
    };
    assert_eq!(seen.first(), Some(&search(Device::Drive, "", 0)));
    assert!(seen.contains(&search(Device::Drive, "", 1)));
    assert!(seen.contains(&search(Device::Phone, "Camera", 1)));
    assert_eq!(seen.last(), Some(&search(Device::Phone, "Camera", 2)));
    assert!(prepare(true, &mut |_| {}).is_err());
}

#[test]
fn progress_follows_the_current_file() {
    let big = "x".repeat(3 << 20);
    let setup = Setup::new(&[("a.mp4", &big), ("b.jpg", "bbb")], &[]);
    let mut seen = Vec::new();
    setup.run_with(&AtomicBool::new(false), &mut |p| {
        assert!(p.file_bytes_done <= p.file_size && p.bytes_done <= p.bytes_total);
        seen.push((p.file.clone(), p.file_bytes_done, p.is_finishing_file()));
    });
    let size = 3 << 20;
    assert_eq!(seen[0], ("a.mp4".into(), 0, false));
    assert!(seen.iter().any(|(_, done, _)| (1..size).contains(done)));
    assert!(seen.contains(&("a.mp4".into(), size, true)));
    assert!(seen.contains(&("b.jpg".into(), 0, false)));
}

/// A pipe that nobody writes to never answers, like a phone that is stuck.
#[cfg(unix)]
#[test]
fn a_phone_that_stops_responding_can_be_cancelled() {
    let setup = Setup::new(&[("a.jpg", "aaa"), ("b.jpg", "bbb")], &[]);
    let job = setup.job();
    let stuck = setup.phone.path().join("b.jpg");
    fs::remove_file(&stuck).unwrap();
    let made = std::process::Command::new("mkfifo").arg(&stuck).status();
    assert!(made.unwrap().success());

    let cancel = AtomicBool::new(false);
    let report = std::thread::scope(|scope| {
        scope.spawn(|| {
            std::thread::sleep(Duration::from_millis(300));
            cancel.store(true, Ordering::Relaxed);
        });
        job.run(&cancel, &mut |_| {}).unwrap()
    });
    assert_eq!(report.stopped.as_deref(), Some("The backup was cancelled"));
    assert_eq!(report.copied.len(), 1);
    assert_eq!(setup.drive_files(), ["a.jpg"]);
}

/// Uses a stand-in for adb that runs the phone's commands on this computer.
#[cfg(unix)]
fn usb_debugging(folder: &Path) -> PhoneFolder {
    static FAKE: std::sync::Once = std::sync::Once::new();
    FAKE.call_once(|| {
        let fake = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/support/fake-adb");
        // Set once, before any test uses it.
        unsafe { std::env::set_var(photos_backup_tool::adb::PROGRAM_VARIABLE, fake) };
    });
    PhoneFolder::UsbDebugging(folder.to_str().unwrap().into())
}

#[cfg(unix)]
#[test]
fn backs_up_by_usb_debugging() {
    let setup = Setup::new(
        &[
            ("Camera/it's a.jpg", "aaa"),
            ("b c.mp4", "bb"),
            ("notes.txt", "x"),
        ],
        &[("old.jpg", "o")],
    );
    let cancel = AtomicBool::new(false);
    let prepare = || {
        Job::prepare(
            usb_debugging(setup.phone.path()),
            setup.drive.path(),
            &cancel,
            |_| {},
        )
        .unwrap()
    };
    let job = prepare();
    assert!(job.uses_usb_debugging());
    assert_eq!(job.preview().files_to_copy, 2);
    assert_eq!(job.preview().ignored, ["notes.txt"]);
    let report = job.run(&cancel, &mut |_| {}).unwrap();
    assert_eq!((report.copied.len(), report.failed.len()), (2, 0));
    assert_eq!(setup.on_drive("Camera/it's a.jpg"), "aaa");
    assert_eq!(setup.on_drive("b c.mp4"), "bb");
    let modified = fs::metadata(setup.drive.path().join("b c.mp4"))
        .unwrap()
        .modified();
    assert_eq!(
        modified.unwrap(),
        UNIX_EPOCH + Duration::from_secs(1_600_000_000)
    );

    let again = prepare();
    assert_eq!(again.preview().files_to_copy, 0);
    let report = again.run(&cancel, &mut |_| {}).unwrap();
    assert_eq!((report.copied.len(), report.already_there.len()), (0, 2));
}

#[cfg(unix)]
#[test]
fn usb_debugging_reports_files_that_cannot_be_read() {
    let setup = Setup::new(&[("a.jpg", "aaa"), ("b.jpg", "bbb")], &[]);
    let cancel = AtomicBool::new(false);
    let job = Job::prepare(
        usb_debugging(setup.phone.path()),
        setup.drive.path(),
        &cancel,
        |_| {},
    )
    .unwrap();
    fs::remove_file(setup.phone.path().join("b.jpg")).unwrap();
    let report = job.run(&cancel, &mut |_| {}).unwrap();
    assert_eq!(report.copied.len(), 1);
    assert_eq!(report.failed.len(), 1);
    assert_eq!(report.failed[0].path, "b.jpg");
    assert_eq!(setup.drive_files(), ["a.jpg"]);

    let missing = usb_debugging(&setup.phone.path().join("missing"));
    assert!(Job::prepare(missing, setup.drive.path(), &cancel, |_| {}).is_err());
}
