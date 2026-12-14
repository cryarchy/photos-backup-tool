use dioxus::prelude::*;
use photos_backup_tool::format;
use photos_backup_tool::progress::{Progress, Stage};

use crate::ui::components::{Button, Card, Page, ProgressBar};

/// Shows the progress of a backup. `progress` is missing until the first file.
#[component]
pub fn RunningView(progress: Option<Progress>, on_cancel: EventHandler) -> Element {
    let mut cancelling = use_signal(|| false);
    let cancel = move |_| {
        cancelling.set(true);
        on_cancel.call(());
    };
    rsx! {
        Page {
            title: title(progress.as_ref()),
            subtitle: "Keep the phone and drive connected.",
            actions: rsx! {
                Button {
                    label: if cancelling() { "Cancelling…" } else { "Cancel" },
                    disabled: cancelling(),
                    on_click: cancel,
                }
            },
            Card {
                ProgressBar {
                    label: "Backup progress",
                    percent: progress.as_ref().map(Progress::percent),
                }
                if let Some(progress) = progress {
                    ProgressDetails { progress }
                }
            }
        }
    }
}

#[component]
fn ProgressDetails(progress: Progress) -> Element {
    let files = format!(
        "{} of {}",
        format::thousands(progress.files_done),
        format::count(progress.files_total, "file")
    );
    let bytes = format!(
        "{} of {}",
        format::size(progress.bytes_done),
        format::size(progress.bytes_total)
    );
    rsx! {
        div { class: "progress-details",
            span { "{files}" }
            span { "{bytes}" }
        }
        p { class: "muted small one-line", "{progress.file}" }
    }
}

fn title(progress: Option<&Progress>) -> &'static str {
    match progress.map(|progress| progress.stage) {
        None => "Getting ready",
        Some(Stage::Checking) => "Checking existing copies",
        Some(Stage::Copying) => "Copying to the drive",
    }
}
