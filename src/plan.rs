//! Compares the phone with the drive and decides what to copy.

use std::collections::{HashMap, HashSet};

use crate::drive::DriveRules;
use crate::scan::Scan;
use crate::{FileEntry, Pairing, Problem};

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Plan {
    /// Files to copy. No destination exists on the drive yet.
    pub copy: Vec<Pairing>,
    /// Files with a same-sized copy on the drive. Size alone does not prove the
    /// contents match, so these must be verified before being called backed up.
    pub present: Vec<Pairing>,
    /// Files that this drive cannot store.
    pub problems: Vec<Problem>,
}

/// Same-sized files whose contents turned out to differ.
pub type Different = HashSet<Pairing>;

/// Plans a backup. Never plans to replace or remove anything on the drive.
pub fn plan(phone: &[FileEntry], drive: &Scan, rules: DriveRules, different: &Different) -> Plan {
    let mut planner = Planner::new(drive, rules, different);
    // Files that can keep their own name go first, so that a numbered copy of
    // one photo never takes the name of another.
    let clashes: Vec<_> = sorted(phone)
        .into_iter()
        .filter(|file| !planner.place_by_name(file))
        .collect();
    for file in clashes {
        planner.place_by_number(file);
    }
    planner.plan
}

/// Sorting gives the same plan on every run, whatever order the phone uses.
fn sorted(files: &[FileEntry]) -> Vec<&FileEntry> {
    let mut files: Vec<_> = files.iter().collect();
    files.sort_by(|a, b| a.path.cmp(&b.path));
    files
}

struct Planner<'a> {
    rules: DriveRules,
    different: &'a Different,
    /// Names in use on the drive, with the size if it is a file.
    on_drive: HashMap<String, Option<u64>>,
    /// Names already paired with a phone file in this plan.
    claimed: HashSet<String>,
    plan: Plan,
}

/// What a name on the drive means for a phone file.
enum Place {
    Free,
    /// Holds a file of the same size, which may be a copy.
    Match,
    Taken,
}

impl<'a> Planner<'a> {
    fn new(drive: &Scan, rules: DriveRules, different: &'a Different) -> Self {
        let others = drive.other.iter().map(|path| (path, None));
        let files = drive
            .files
            .values()
            .map(|file| (&file.path, Some(file.size)));
        Self {
            rules,
            different,
            on_drive: others
                .chain(files)
                .map(|(path, size)| (rules.key(path), size))
                .collect(),
            claimed: HashSet::new(),
            plan: Plan::default(),
        }
    }

    /// Returns false if the file's own name is taken.
    fn place_by_name(&mut self, file: &FileEntry) -> bool {
        if !self.rules.allows_name(&file.path) {
            self.reject(file, "The drive does not allow this file name");
            return true;
        }
        self.try_place(file, file.path.clone())
    }

    fn place_by_number(&mut self, file: &FileEntry) {
        let mut number = 2;
        while !self.try_place(file, numbered(&file.path, number)) {
            number += 1;
        }
    }

    /// Returns false if `destination` is taken.
    fn try_place(&mut self, file: &FileEntry, destination: String) -> bool {
        let pairing = Pairing {
            source: file.clone(),
            destination,
        };
        match self.look_up(&pairing) {
            Place::Taken => return false,
            Place::Free if !self.rules.allows_size(file.size) => {
                self.reject(file, "The file is too large for this drive's format");
                return true;
            }
            Place::Free => self.plan.copy.push(pairing.clone()),
            Place::Match => self.plan.present.push(pairing.clone()),
        }
        self.claimed.insert(self.rules.key(&pairing.destination));
        true
    }

    fn look_up(&self, pairing: &Pairing) -> Place {
        let key = self.rules.key(&pairing.destination);
        if self.claimed.contains(&key) || self.different.contains(pairing) {
            return Place::Taken;
        }
        match self.on_drive.get(&key) {
            None => Place::Free,
            Some(size) if *size == Some(pairing.source.size) => Place::Match,
            Some(_) => Place::Taken,
        }
    }

    fn reject(&mut self, file: &FileEntry, reason: &str) {
        self.plan.problems.push(Problem::new(&file.path, reason));
    }
}

/// `Camera/a.jpg` becomes `Camera/a (2).jpg`.
fn numbered(path: &str, number: u32) -> String {
    let name_start = path.rfind('/').map_or(0, |slash| slash + 1);
    match path.rfind('.') {
        Some(dot) if dot > name_start => {
            format!("{} ({number}){}", &path[..dot], &path[dot..])
        }
        _ => format!("{path} ({number})"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
            files: files(on_drive)
                .into_iter()
                .map(|f| (f.path.clone(), f))
                .collect(),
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
        assert_eq!(crate::total_size(&result.copy), 5);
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
    fn avoids_names_taken_by_folders_and_links() {
        let drive = Scan {
            other: vec!["folder.jpg".into()],
            ..Default::default()
        };
        let result = plan(
            &files(&[("folder.jpg", 1)]),
            &drive,
            DriveRules::default(),
            &Different::new(),
        );
        assert_eq!(pairs(&result.copy), [("folder.jpg", "folder (2).jpg")]);
    }
}
