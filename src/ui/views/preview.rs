use dioxus::prelude::*;
use photos_backup_tool::format;
use photos_backup_tool::job::Preview;

use super::file_lists::{IgnoredList, ProblemList};
use crate::ui::components::{Button, ButtonKind, Notice, Page, Stat, Stats, Tone};

/// Shows what the backup would do, before anything is copied.
#[component]
pub fn PreviewView(preview: Preview, on_back: EventHandler, on_start: EventHandler) -> Element {
    let fits = preview.fits();
    rsx! {
        Page {
            title: title(&preview),
            actions: rsx! {
                Button { label: "Back", on_click: on_back }
                if let Some(label) = start_label(&preview) {
                    Button {
                        label,
                        kind: ButtonKind::Primary,
                        disabled: !fits,
                        on_click: on_start,
                    }
                }
            },
            if !fits {
                Notice { tone: Tone::Error,
                    "There is not enough space on the drive. Free up some space, then try again."
                }
            }
            Stats {
                Stat { value: format::thousands(preview.files_to_copy), label: "to copy" }
                Stat { value: format::size(preview.bytes_to_copy), label: "space needed" }
                Stat { value: format::size(preview.free_space), label: "free on the drive" }
                Stat {
                    value: format::thousands(preview.files_on_drive),
                    label: "already on the drive",
                }
            }
            ProblemList { problems: preview.problems }
            IgnoredList { paths: preview.ignored }
        }
    }
}

fn title(preview: &Preview) -> String {
    match (preview.files_to_copy, preview.files_on_drive) {
        (0, 0) => "No photos or videos to back up".into(),
        (0, _) => "No new photos or videos".into(),
        (new, _) => format!("{} to back up", format::count(new, "new item")),
    }
}

/// Copies that are already there can still be checked against the phone.
fn start_label(preview: &Preview) -> Option<&'static str> {
    match (preview.files_to_copy, preview.files_on_drive) {
        (0, 0) => None,
        (0, _) => Some("Check copies"),
        _ => Some("Back up"),
    }
}
