use dioxus::prelude::*;

use crate::ui::components::{Card, Page, ProgressBar};

#[component]
pub fn ScanningView() -> Element {
    rsx! {
        Page {
            title: "Looking for new photos",
            subtitle: "Comparing your phone with the drive. This can take a minute.",
            Card {
                ProgressBar { label: "Looking for new photos" }
            }
        }
    }
}
