use dioxus::prelude::*;
use photos_backup_tool::format;

use super::cancel_button::CancelButton;
use crate::ui::components::{Card, Page, ProgressBar};

/// Shown while both folders are looked through. `found` is the number of files
/// on the phone so far.
#[component]
pub fn ScanningView(found: usize, on_cancel: EventHandler) -> Element {
    let found = format::count(found, "file");
    rsx! {
        Page {
            title: "Looking for new photos",
            subtitle: "Folders with thousands of files can take several minutes.",
            actions: rsx! {
                CancelButton { on_cancel }
            },
            Card {
                ProgressBar { label: "Looking for new photos" }
                div { class: "progress-details",
                    span { "{found} found on the phone" }
                }
            }
        }
    }
}
