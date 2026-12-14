//! Compares the phone with the drive and decides what to copy.

use std::collections::{HashMap, HashSet};

use crate::drive::DriveRules;
use crate::scan::Scan;
use crate::{FileEntry, Problem};

/// A phone file and its place in the backup folder.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Pairing {
    pub source: FileEntry,
    /// Path relative to the backup folder.
    pub destination: String,
}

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

impl Plan {
    pub fn bytes_to_copy(&self) -> u64 {
        self.copy.iter().map(|item| item.source.size).sum()
    }
}

/// Phone and drive paths of same-sized files whose contents turned out to differ.
pub type Different = HashSet<(String, String)>;

/// Plans a backup. Never plans to replace or remove anything on the drive.
pub fn plan(phone: &[FileEntry], drive: &Scan, rules: DriveRules, different: &Different) -> Plan {
    let mut planner = Planner {
        rules,
        different,
        on_drive: HashMap::new(),
        claimed: HashSet::new(),
        plan: Plan::default(),
    };
    for path in &drive.other {
        planner.on_drive.insert(planner.key(path), None);
    }
    for file in &drive.files {
        planner
            .on_drive
            .insert(planner.key(&file.path), Some(file.size));
    }

    // Sorting gives the same result on every run, whatever order the phone uses.
    let mut phone: Vec<&FileEntry> = phone.iter().collect();
    phone.sort_by(|a, b| a.path.cmp(&b.path));

    // Files that can keep their own name go first, so that a numbered copy of
    // one photo never takes the name of another.
    let mut clashes = Vec::new();
    for file in phone {
        if !rules.allows_name(&file.path) {
            planner.reject(file, "The drive does not allow this file name");
        } else if !planner.try_place(file, file.path.clone()) {
            clashes.push(file);
        }
    }
    for file in clashes {
        let mut number = 2;
        while !planner.try_place(file, numbered(&file.path, number)) {
            number += 1;
        }
    }
    planner.plan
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

impl Planner<'_> {
    fn key(&self, path: &str) -> String {
        if self.rules.ignores_case {
            path.to_lowercase()
        } else {
            path.into()
        }
    }

    /// Pairs the file with `destination`, or returns false if the name is taken.
    fn try_place(&mut self, file: &FileEntry, destination: String) -> bool {
        let key = self.key(&destination);
        if self.claimed.contains(&key) {
            return false;
        }
        let pair = (file.path.clone(), destination.clone());
        let present = match self.on_drive.get(&key) {
            Some(&size) if size == Some(file.size) && !self.different.contains(&pair) => true,
            Some(_) => return false,
            None => false,
        };
        if !present && self.rules.max_file_size.is_some_and(|max| file.size > max) {
            self.reject(file, "The file is too large for this drive's format");
            return true;
        }
        self.claimed.insert(key);
        let pairing = Pairing {
            source: file.clone(),
            destination,
        };
        if present {
            self.plan.present.push(pairing);
        } else {
            self.plan.copy.push(pairing);
        }
        true
    }

    fn reject(&mut self, file: &FileEntry, reason: &str) {
        self.plan.problems.push(Problem {
            path: file.path.clone(),
            reason: reason.into(),
        });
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
