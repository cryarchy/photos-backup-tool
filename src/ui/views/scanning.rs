use dioxus::prelude::*;
use photos_backup_tool::format;
use photos_backup_tool::progress::{Device, Search};

use super::cancel_button::CancelButton;
use super::steps::{BackupSteps, Step};
use crate::ui::components::{Card, Elapsed, Page, ProgressBar, WhenQuiet};

/// Shown while both folders are looked through. `search` is missing until they
/// have been opened.
#[component]
pub fn ScanningView(search: Option<Search>, on_cancel: EventHandler) -> Element {
    rsx! {
        Page {
            title: "Finding files",
            subtitle: "Nothing is being copied yet. You will see what is new first.",
            actions: rsx! {
                CancelButton { on_cancel }
            },
            BackupSteps { current: Step::Find }
            Card {
                ProgressBar { label: "Finding files" }
                match search {
                    Some(search) => rsx! {
                        SearchDetails { search }
                    },
                    None => rsx! {
                        p { class: "progress-details", "Opening the folders" }
                    },
                }
            }
        }
    }
}

#[component]
fn SearchDetails(search: Search) -> Element {
    let device = search.device.name();
    let files = format::count(search.files, "file");
    let folder = match search.folder.as_str() {
        "" => "the chosen folder",
        folder => folder,
    };
    rsx! {
        div { class: "progress-details",
            span { "{files} found on the {device}" }
            Elapsed {}
        }
        p { class: "muted small one-line", "Looking in {folder}" }
        if search.device == Device::Phone {
            WhenQuiet { activity: format!("{folder} {files}"), after: 10,
                p { class: "muted small",
                    "Waiting for the phone to list this folder. A folder with thousands of files "
                    "can take several minutes, and the count will not change until it is ready."
                }
            }
        }
    }
}
