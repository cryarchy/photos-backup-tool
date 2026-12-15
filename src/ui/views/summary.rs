use dioxus::prelude::*;
use photos_backup_tool::backup::Report;
use photos_backup_tool::format;

use super::file_lists::{IgnoredList, ProblemList};
use crate::ui::components::{Button, ButtonKind, Notice, Page, Stat, Stats, Tone};

#[component]
pub fn SummaryView(
    report: Report,
    ignored: Vec<String>,
    usb_debugging: bool,
    on_done: EventHandler,
) -> Element {
    let outcome = Outcome::of(&report);
    rsx! {
        Page {
            title: outcome.title(),
            actions: rsx! {
                Button { label: "Done", kind: ButtonKind::Primary, on_click: on_done }
            },
            Notice { tone: outcome.tone(), {outcome.message()} }
            Stats {
                Stat { value: format::thousands(report.copied.len()), label: "copied and checked" }
                Stat {
                    value: format::thousands(report.already_there.len()),
                    label: "already there and checked",
                }
                Stat { value: format::thousands(report.failed.len()), label: "not backed up" }
            }
            if usb_debugging {
                Notice { tone: Tone::Warning,
                    "If you are done, turn off USB debugging in the phone's Developer options."
                }
            }
            ProblemList { problems: report.failed }
            IgnoredList { paths: ignored }
        }
    }
}

enum Outcome {
    Complete,
    SomeFailed,
    Stopped(String),
}

impl Outcome {
    fn of(report: &Report) -> Self {
        match &report.stopped {
            Some(reason) => Self::Stopped(reason.clone()),
            None if report.failed.is_empty() => Self::Complete,
            None => Self::SomeFailed,
        }
    }

    fn title(&self) -> &'static str {
        match self {
            Self::Complete => "Backup complete",
            Self::SomeFailed => "Some items were not backed up",
            Self::Stopped(_) => "Backup not finished",
        }
    }

    fn tone(&self) -> Tone {
        match self {
            Self::Complete => Tone::Success,
            Self::SomeFailed | Self::Stopped(_) => Tone::Warning,
        }
    }

    fn message(&self) -> String {
        match self {
            Self::Complete => "Every photo and video found in this phone folder is on the \
                drive, and each copy matches the original."
                .into(),
            Self::SomeFailed => "Do not delete the items listed below from your phone. \
                Run the backup again to retry them."
                .into(),
            Self::Stopped(reason) => format!(
                "{reason}. Do not delete anything from your phone yet. \
                Run the backup again to continue where it left off."
            ),
        }
    }
}
