use std::fs;
use std::os::unix::fs::symlink;

use photos_backup_tool::FileEntry;
use photos_backup_tool::drive::DriveRules;
use photos_backup_tool::phone;
use photos_backup_tool::plan::{Different, Pairing, Plan, plan};
use photos_backup_tool::scan::{Scan, scan};

const GIB: u64 = 1 << 30;

fn files(list: &[(&str, u64)]) -> Vec<FileEntry> {
    list.iter()
        .map(|&(path, size)| FileEntry {
            path: path.into(),
            size,
            modified: 0,
        })
        .collect()
}

fn run(phone: &[(&str, u64)], on_drive: &[(&str, u64)], filesystem: &str) -> Plan {
    let drive = Scan {
        files: files(on_drive),
        ..Default::default()
    };
    plan(
        &files(phone),
        &drive,
        DriveRules::for_filesystem(filesystem),
        &Different::new(),
    )
}

fn pairs(list: &[Pairing]) -> Vec<(&str, &str)> {
    list.iter()
        .map(|p| (p.source.path.as_str(), p.destination.as_str()))
        .collect()
}

/// The drive as it would be after the plan's copies are made.
fn after(on_drive: &[(&str, u64)], plan: &Plan) -> Vec<(String, u64)> {
    let mut result: Vec<_> = on_drive.iter().map(|&(p, s)| (p.into(), s)).collect();
    result.extend(
        plan.copy
            .iter()
            .map(|p| (p.destination.clone(), p.source.size)),
    );
    result
}

#[test]
fn copies_only_what_is_missing() {
    let result = run(
        &[("new.jpg", 5), ("old.jpg", 7)],
        &[("old.jpg", 7), ("gone from phone.jpg", 9)],
        "ext4",
    );
    assert_eq!(pairs(&result.copy), [("new.jpg", "new.jpg")]);
    assert_eq!(pairs(&result.present), [("old.jpg", "old.jpg")]);
    assert_eq!(result.bytes_to_copy(), 5);
}

#[test]
fn same_name_in_different_folders_is_not_a_match() {
    let result = run(&[("a/1.jpg", 5)], &[("b/1.jpg", 5)], "ext4");
    assert_eq!(pairs(&result.copy), [("a/1.jpg", "a/1.jpg")]);
}

#[test]
fn keeps_both_versions_when_sizes_differ() {
    let result = run(&[("c/a.jpg", 20)], &[("c/a.jpg", 10)], "ext4");
    assert_eq!(pairs(&result.copy), [("c/a.jpg", "c/a (2).jpg")]);

    let result = run(
        &[("a.jpg", 30)],
        &[("a.jpg", 10), ("a (2).jpg", 20)],
        "ext4",
    );
    assert_eq!(pairs(&result.copy), [("a.jpg", "a (3).jpg")]);

    let result = run(
        &[("a.jpg", 20)],
        &[("a.jpg", 10), ("a (2).jpg", 20)],
        "ext4",
    );
    assert_eq!(pairs(&result.present), [("a.jpg", "a (2).jpg")]);
}

#[test]
fn a_numbered_copy_never_takes_another_photos_name() {
    let result = run(&[("a.jpg", 20), ("a (2).jpg", 5)], &[("a.jpg", 10)], "ext4");
    assert_eq!(
        pairs(&result.copy),
        [("a (2).jpg", "a (2).jpg"), ("a.jpg", "a (3).jpg")]
    );
}

#[test]
fn names_differing_only_by_case_are_both_kept() {
    let phone = [("IMG.jpg", 5), ("img.jpg", 5)];
    assert_eq!(
        pairs(&run(&phone, &[], "ext4").copy),
        [("IMG.jpg", "IMG.jpg"), ("img.jpg", "img.jpg")]
    );
    assert_eq!(
        pairs(&run(&phone, &[], "exfat").copy),
        [("IMG.jpg", "IMG.jpg"), ("img.jpg", "img (2).jpg")]
    );
}

#[test]
fn a_second_run_copies_nothing() {
    let phone = [
        ("a.jpg", 20),
        ("a (2).jpg", 5),
        ("A.jpg", 20),
        ("new.mp4", 99),
    ];
    let drive = [("a.jpg", 10)];
    for filesystem in ["ext4", "exfat", "vfat", "ntfs3"] {
        let first = run(&phone, &drive, filesystem);
        let drive = after(&drive, &first);
        let drive: Vec<_> = drive.iter().map(|(p, s)| (p.as_str(), *s)).collect();
        let second = run(&phone, &drive, filesystem);
        assert!(second.copy.is_empty(), "{filesystem}: {:?}", second.copy);
        assert_eq!(second.present.len(), phone.len(), "{filesystem}");
    }
}

#[test]
fn reports_files_the_drive_cannot_hold() {
    let phone = [
        ("big.mp4", 4 * GIB),
        ("fits.mp4", 4 * GIB - 1),
        ("10:30.jpg", 1),
    ];
    let result = run(&phone, &[], "vfat");
    assert_eq!(pairs(&result.copy), [("fits.mp4", "fits.mp4")]);
    let rejected: Vec<_> = result.problems.iter().map(|p| p.path.as_str()).collect();
    assert_eq!(rejected, ["10:30.jpg", "big.mp4"]);

    assert_eq!(run(&phone, &[], "ext4").copy.len(), 3);
}

#[test]
fn scans_a_real_folder() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join("Camera/folder.jpg")).unwrap();
    fs::write(dir.path().join("Camera/a.jpg"), "12345").unwrap();
    symlink("a.jpg", dir.path().join("Camera/link.jpg")).unwrap();

    let found = scan(dir.path()).unwrap();
    assert_eq!(found.files.len(), 1);
    assert_eq!(found.files[0].path, "Camera/a.jpg");
    assert_eq!(found.files[0].size, 5);
    assert!(found.files[0].modified > 1_700_000_000);

    // Names taken by a folder or link are avoided rather than overwritten.
    let phone = files(&[("Camera/folder.jpg", 1), ("Camera/link.jpg", 5)]);
    let result = plan(&phone, &found, DriveRules::default(), &Different::new());
    assert_eq!(
        pairs(&result.copy),
        [
            ("Camera/folder.jpg", "Camera/folder (2).jpg"),
            ("Camera/link.jpg", "Camera/link (2).jpg")
        ]
    );

    assert!(scan(&dir.path().join("missing")).is_err());
}

#[test]
fn phone_scan_separates_media_from_the_rest() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join(".thumbnails")).unwrap();
    for name in [
        "it's a \"photo\" é.jpg",
        "line\nbreak.mp4",
        "notes.txt",
        ".trashed-1-a.jpg",
        ".thumbnails/1.jpg",
    ] {
        fs::write(dir.path().join(name), "123").unwrap();
    }
    let found = phone::scan(dir.path()).unwrap();
    let mut media: Vec<_> = found.media.iter().map(|f| f.path.as_str()).collect();
    media.sort();
    assert_eq!(media, ["it's a \"photo\" é.jpg", "line\nbreak.mp4"]);
    assert_eq!(found.ignored, ["notes.txt"]);
    assert!(found.problems.is_empty());
}
