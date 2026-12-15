use dioxus::prelude::*;
use photos_backup_tool::settings::Settings;

use super::closing::use_hide_on_close;
use super::views::{PreviewView, RunningView, ScanningView, SetupView, SummaryView};
use super::worker::{Command, Screen, use_worker};

/// Shows the current screen, and passes what the user does on it to the worker.
#[component]
pub fn App() -> Element {
    use_hide_on_close();
    let mut settings = use_signal(Settings::load);
    let mut screen = use_signal(Screen::start);
    let worker = use_worker(screen);
    let go_to_start = move |_| screen.set(Screen::start());

    match &*screen.read() {
        Screen::Setup { error } => rsx! {
            SetupView {
                settings: settings(),
                error: error.clone(),
                on_change: move |changed| {
                    save(&changed);
                    settings.set(changed);
                },
                on_continue: move |_| {
                    if let Some(command) = prepare_command(&settings.read()) {
                        worker.send(command);
                    }
                },
            }
        },
        Screen::Scanning { search, cancel } => {
            let cancel = cancel.clone();
            rsx! {
                ScanningView { search: search.clone(), on_cancel: move |_| cancel.set() }
            }
        }
        Screen::Preview { job, preview } => {
            let job = job.clone();
            rsx! {
                PreviewView {
                    preview: preview.clone(),
                    on_back: go_to_start,
                    on_start: move |_| worker.send(Command::Run(job.clone())),
                }
            }
        }
        Screen::Running { progress, cancel } => {
            let cancel = cancel.clone();
            rsx! {
                RunningView {
                    progress: progress.clone(),
                    on_cancel: move |_| cancel.set(),
                }
            }
        }
        Screen::Summary {
            report,
            ignored,
            usb_debugging,
        } => rsx! {
            SummaryView {
                report: report.clone(),
                ignored: ignored.clone(),
                usb_debugging: *usb_debugging,
                on_done: go_to_start,
            }
        },
    }
}

/// Forgetting the folders is only an inconvenience, so it does not interrupt.
fn save(settings: &Settings) {
    if let Err(error) = settings.save() {
        eprintln!("The chosen folders could not be saved: {error}");
    }
}

fn prepare_command(settings: &Settings) -> Option<Command> {
    Some(Command::Prepare {
        phone_folder: settings.phone()?,
        backup_folder: settings.backup_folder.clone()?,
    })
}
