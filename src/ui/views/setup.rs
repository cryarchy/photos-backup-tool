use std::path::PathBuf;
use std::time::Duration;

use dioxus::prelude::*;
use photos_backup_tool::settings::Settings;
use photos_backup_tool::{adb, phone};

use super::phone_folder_picker::PhoneFolderPicker;
use super::usb_debugging::test_connection;
use crate::ui::components::{
    Button, ButtonKind, Card, Choice, ChoiceOption, FolderField, Notice, Page, Tone,
};
use crate::ui::folder_dialog;

const SHARED_HINT: &str = if cfg!(windows) {
    "Phones connected for “File transfer” cannot be opened on Windows yet. Use USB debugging, or \
    choose an ordinary folder, such as one on the phone's memory card."
} else {
    "Connect the phone by USB and choose “File transfer” on it. Photos are usually in DCIM."
};

const USB_DEBUGGING_HINT: &str = "Connect the phone by USB. Photos are usually in DCIM.";

const START_FOLDER_LIMIT: Duration = Duration::from_secs(3);

/// Where the folders are chosen.
#[component]
pub fn SetupView(
    settings: Settings,
    error: Option<String>,
    on_change: EventHandler<Settings>,
    on_continue: EventHandler,
) -> Element {
    let mut picking = use_signal(|| false);
    let usb_debugging = settings.usb_debugging;
    let mut test = use_resource(use_reactive!(|usb_debugging| async move {
        match usb_debugging {
            true => Some(test_connection().await),
            false => None,
        }
    }));
    if picking() {
        let start = settings.phone_path.clone();
        return rsx! {
            PhoneFolderPicker {
                start,
                on_choose: move |path| {
                    picking.set(false);
                    on_change.call(Settings {
                        phone_path: Some(path),
                        ..settings.clone()
                    });
                },
                on_cancel: move |_| picking.set(false),
            }
        };
    }
    let connected = !usb_debugging || matches!(&*test.read(), Some(Some(Ok(_))));
    let ready = connected && settings.phone().is_some() && settings.backup_folder.is_some();
    rsx! {
        Page {
            title: "Back up your phone",
            subtitle: "Copies new photos and videos to your drive. Nothing is ever deleted.",
            actions: rsx! {
                Button {
                    label: "Continue",
                    kind: ButtonKind::Primary,
                    disabled: !ready,
                    on_click: on_continue,
                }
            },
            if let Some(error) = error {
                Notice { tone: Tone::Error, "{error}" }
            }
            ConnectionField { settings: settings.clone(), on_change }
            if usb_debugging {
                ConnectionTest {
                    result: test.read().clone().flatten(),
                    on_retry: move |_| test.restart(),
                }
                FolderField {
                    label: "Phone folder",
                    hint: USB_DEBUGGING_HINT,
                    value: settings.phone_path.as_deref().map(adb::describe),
                    on_choose: move |_| picking.set(true),
                }
            } else {
                PhoneField { settings: settings.clone(), on_change }
            }
            BackupField { settings, on_change }
        }
    }
}

#[component]
fn ConnectionField(settings: Settings, on_change: EventHandler<Settings>) -> Element {
    let options = vec![
        ChoiceOption {
            label: "File transfer",
            detail: "Needs no change to the phone's settings, but can be slow, and can stop \
                responding with folders that hold tens of thousands of files."
                .into(),
        },
        ChoiceOption {
            label: "USB debugging",
            detail: "Faster and more reliable. Turn it on in the phone's Developer options, and \
                turn it off again when you are done, as it gives this computer full access to \
                the phone."
                .into(),
        },
    ];
    rsx! {
        Card {
            p { class: "folder-field-label", "Connect the phone by" }
            Choice {
                name: "connection",
                options,
                selected: usize::from(settings.usb_debugging),
                on_select: move |index| {
                    on_change.call(Settings {
                        usb_debugging: index == 1,
                        ..settings.clone()
                    })
                },
            }
        }
    }
}

/// Shows whether the phone answers by USB debugging. Nothing can start until it does.
#[component]
fn ConnectionTest(result: Option<Result<String, String>>, on_retry: EventHandler) -> Element {
    let testing = result.is_none();
    rsx! {
        match result {
            None => rsx! {
                Notice { tone: Tone::Warning, "Testing the connection to the phone…" }
            },
            Some(Ok(model)) => rsx! {
                Notice { tone: Tone::Success, "Connected to {model} by USB debugging." }
            },
            Some(Err(error)) => rsx! {
                Notice { tone: Tone::Error, "{error}" }
            },
        }
        div {
            Button { label: "Test again", disabled: testing, on_click: on_retry }
        }
    }
}

#[component]
fn PhoneField(settings: Settings, on_change: EventHandler<Settings>) -> Element {
    let value = settings.phone_folder.as_deref().map(phone::describe);
    let choose = move |_| {
        let settings = settings.clone();
        async move {
            let last = settings.phone_folder.clone();
            let start =
                start_folder(move || existing(last).or_else(phone::connected_storage)).await;
            if let Some(folder) = folder_dialog::choose("Choose a phone folder", start).await {
                on_change.call(Settings {
                    phone_folder: Some(folder),
                    ..settings
                });
            }
        }
    };
    rsx! {
        FolderField {
            label: "Phone folder",
            hint: SHARED_HINT,
            value,
            on_choose: choose,
        }
    }
}

#[component]
fn BackupField(settings: Settings, on_change: EventHandler<Settings>) -> Element {
    let value = settings
        .backup_folder
        .as_deref()
        .map(|folder| folder.display().to_string());
    let choose = move |_| {
        let settings = settings.clone();
        async move {
            let last = settings.backup_folder.clone();
            let start = start_folder(move || existing(last)).await;
            if let Some(folder) = folder_dialog::choose("Choose a backup folder", start).await {
                on_change.call(Settings {
                    backup_folder: Some(folder),
                    ..settings
                });
            }
        }
    };
    rsx! {
        FolderField {
            label: "Backup folder",
            hint: "A folder on your external drive. Use a separate one for each phone folder.",
            value,
            on_choose: choose,
        }
    }
}

fn existing(folder: Option<PathBuf>) -> Option<PathBuf> {
    folder.filter(|folder| folder.is_dir())
}

/// Finds the folder to show first. A phone that has stopped responding must not
/// freeze the window, so this soon goes on without one.
async fn start_folder(find: impl FnOnce() -> Option<PathBuf> + Send + 'static) -> Option<PathBuf> {
    let search = tokio::task::spawn_blocking(find);
    tokio::time::timeout(START_FOLDER_LIMIT, search)
        .await
        .ok()?
        .ok()?
}
