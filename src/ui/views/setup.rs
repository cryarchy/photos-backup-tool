use std::path::PathBuf;
use std::time::Duration;

use dioxus::prelude::*;
use photos_backup_tool::phone;
use photos_backup_tool::settings::Settings;

use crate::ui::components::{Button, ButtonKind, FolderField, Notice, Page, Tone};
use crate::ui::folder_dialog;

const PHONE_HINT: &str = if cfg!(windows) {
    "Phones connected by USB cannot be opened on Windows yet. Choose an ordinary folder, such as \
    one on the phone's memory card."
} else {
    "Connect the phone by USB and choose “File transfer” on it. Photos are usually in DCIM."
};

const START_FOLDER_LIMIT: Duration = Duration::from_secs(3);

/// Where the folders are chosen.
#[component]
pub fn SetupView(
    settings: Settings,
    error: Option<String>,
    on_change: EventHandler<Settings>,
    on_continue: EventHandler,
) -> Element {
    let ready = settings.phone_folder.is_some() && settings.backup_folder.is_some();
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
            PhoneField { settings: settings.clone(), on_change }
            BackupField { settings, on_change }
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
            hint: PHONE_HINT,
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
