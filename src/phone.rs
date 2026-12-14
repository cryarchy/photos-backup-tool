//! Lists the files in a phone folder.
//!
//! `list_command` is run in the phone's shell and `parse_listing` reads its
//! output. Running it through adb is not implemented yet.

use crate::media::{Kind, classify};
use crate::{FileEntry, Problem};

#[derive(Debug, Default, PartialEq, Eq)]
pub struct PhoneScan {
    pub media: Vec<FileEntry>,
    /// Files that are not a supported photo or video type.
    pub ignored: Vec<String>,
    pub problems: Vec<Problem>,
}

/// Builds the shell command that lists every file under `folder`.
pub fn list_command(folder: &str) -> String {
    // The trailing slash makes `find` follow /sdcard, which is a symlink.
    let folder = format!("{}/", folder.trim_end_matches('/'));
    format!(
        "find {} -type f -exec stat -c '%s %Y %n' {{}} +",
        shell_quote(&folder)
    )
}

/// Reads the output of `list_command` for the same `folder`.
pub fn parse_listing(folder: &str, output: &[u8]) -> PhoneScan {
    let prefix = format!("{}/", folder.trim_end_matches('/'));
    let mut scan = PhoneScan::default();
    for line in output.split(|&b| b == b'\n').filter(|l| !l.is_empty()) {
        let entry = std::str::from_utf8(line)
            .ok()
            .and_then(|line| parse_line(&prefix, line));
        match entry {
            Some(entry) => match classify(&entry.path) {
                Kind::Media => scan.media.push(entry),
                Kind::Other => scan.ignored.push(entry.path),
                Kind::System => {}
            },
            // Typically a file name containing a line break or invalid text.
            None => scan.problems.push(Problem {
                path: String::from_utf8_lossy(line).into_owned(),
                reason: "The phone listed a file name that could not be read".into(),
            }),
        }
    }
    scan
}

fn parse_line(prefix: &str, line: &str) -> Option<FileEntry> {
    let mut parts = line.splitn(3, ' ');
    let size = parts.next()?.parse().ok()?;
    let modified = parts.next()?.parse().ok()?;
    let path = parts.next()?.strip_prefix(prefix)?.trim_start_matches('/');
    // Never accept a path that could point outside the backup folder.
    if path.split('/').any(|part| matches!(part, "" | "." | "..")) {
        return None;
    }
    Some(FileEntry {
        path: path.into(),
        size,
        modified,
    })
}

fn shell_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_media_and_ignores_the_rest() {
        let scan = parse_listing(
            "/sdcard/DCIM",
            b"10 1700000000 /sdcard/DCIM/Camera/My photo.jpg\n\
              20 1700000001 /sdcard/DCIM/clip.mp4\n\
              5 1700000002 /sdcard/DCIM/.thumbnails/1.jpg\n\
              7 1700000003 /sdcard/DCIM/notes.txt\n",
        );
        assert_eq!(
            scan.media,
            [
                FileEntry {
                    path: "Camera/My photo.jpg".into(),
                    size: 10,
                    modified: 1700000000
                },
                FileEntry {
                    path: "clip.mp4".into(),
                    size: 20,
                    modified: 1700000001
                },
            ]
        );
        assert_eq!(scan.ignored, ["notes.txt"]);
        assert!(scan.problems.is_empty());
    }

    #[test]
    fn reports_lines_it_cannot_trust() {
        let scan = parse_listing(
            "/sdcard/DCIM",
            b"garbage\n1 2 /elsewhere/a.jpg\n1 2 /sdcard/DCIM/../a.jpg\n1 2 /sdcard/DCIM/\xff.jpg\n",
        );
        assert!(scan.media.is_empty());
        assert_eq!(scan.problems.len(), 4);
    }

    #[test]
    fn quotes_folder_names() {
        assert_eq!(
            list_command("/sdcard/Bob's $(pics)/"),
            r"find '/sdcard/Bob'\''s $(pics)/' -type f -exec stat -c '%s %Y %n' {} +"
        );
    }
}
