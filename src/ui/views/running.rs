use dioxus::prelude::*;
use photos_backup_tool::format;
use photos_backup_tool::progress::{Progress, Stage};

use super::cancel_button::CancelButton;
use super::steps::{BackupSteps, Step};
use crate::ui::components::{Card, Elapsed, Page, ProgressBar, WhenQuiet};

/// Shows the progress of a backup. `progress` is missing until the first file.
#[component]
pub fn RunningView(progress: Option<Progress>, on_cancel: EventHandler) -> Element {
    let stage = progress.as_ref().map(|progress| progress.stage);
    rsx! {
        Page {
            title: title(stage),
            subtitle: "Keep the phone and drive connected.",
            actions: rsx! {
                CancelButton { on_cancel }
            },
            BackupSteps { current: step(stage) }
            match progress {
                Some(progress) => rsx! {
                    OverallProgress { progress: progress.clone() }
                    FileProgress { progress }
                },
                None => rsx! {
                    Card {
                        ProgressBar { label: "Getting ready" }
                    }
                },
            }
        }
    }
}

#[component]
fn OverallProgress(progress: Progress) -> Element {
    let files = format!(
        "{} of {}",
        format::thousands(progress.files_done),
        format::count(progress.files_total, "file")
    );
    rsx! {
        Card {
            ProgressBar { label: "All files", percent: progress.percent() }
            div { class: "progress-details",
                span { "{files}" }
                span { {amount(progress.bytes_done, progress.bytes_total)} }
            }
            p { class: "muted small",
                "Time so far: "
                Elapsed {}
            }
        }
    }
}

#[component]
fn FileProgress(progress: Progress) -> Element {
    rsx! {
        Card {
            p { class: "one-line", "{progress.file}" }
            ProgressBar { label: "Current file", percent: progress.file_percent() }
            div { class: "progress-details muted small",
                span { {file_status(&progress)} }
                span { {amount(progress.file_bytes_done, progress.file_size)} }
            }
            if !progress.is_finishing_file() {
                WhenQuiet {
                    activity: format!("{} {}", progress.file, progress.file_bytes_done),
                    after: 10,
                    p { class: "muted small",
                        "Waiting for the phone. Check that it is unlocked and still set to “File transfer”."
                    }
                }
            }
        }
    }
}

fn amount(done: u64, total: u64) -> String {
    format!("{} of {}", format::size(done), format::size(total))
}

fn file_status(progress: &Progress) -> &'static str {
    match (progress.stage, progress.is_finishing_file()) {
        (Stage::Copying, false) => "Copying from the phone",
        (Stage::Copying, true) => "Saving and checking the copy",
        (Stage::Checking, false) => "Reading from the phone",
        (Stage::Checking, true) => "Comparing with the copy on the drive",
    }
}

fn title(stage: Option<Stage>) -> &'static str {
    match stage {
        None => "Getting ready",
        Some(Stage::Checking) => "Checking existing copies",
        Some(Stage::Copying) => "Copying to the drive",
    }
}

fn step(stage: Option<Stage>) -> Step {
    match stage {
        None | Some(Stage::Checking) => Step::Check,
        Some(Stage::Copying) => Step::Copy,
    }
}
