use dioxus::prelude::*;
use photos_backup_tool::adb;

use super::usb_debugging::ask_phone;

use crate::ui::components::{Button, ButtonKind, Card, LinkList, Notice, Page, ProgressBar, Tone};

/// Lets the user find a folder on a phone connected with USB debugging.
#[component]
pub fn PhoneFolderPicker(
    start: Option<String>,
    on_choose: EventHandler<String>,
    on_cancel: EventHandler,
) -> Element {
    let mut folder = use_signal(|| start.unwrap_or_else(|| adb::STORAGE.into()));
    let mut listing = use_resource(move || subfolders(folder()));
    let current = folder();
    let listed = matches!(&*listing.read(), Some(Ok(_)));
    rsx! {
        Page {
            title: "Choose a phone folder",
            subtitle: adb::describe(&current),
            actions: rsx! {
                Button { label: "Cancel", on_click: on_cancel }
                Button {
                    label: "Choose this folder",
                    kind: ButtonKind::Primary,
                    disabled: !listed,
                    on_click: move |_| on_choose.call(folder()),
                }
            },
            if let Some(parent) = adb::parent(&current) {
                div {
                    Button {
                        label: "Up one folder",
                        on_click: move |_| folder.set(parent.clone()),
                    }
                }
            }
            match &*listing.read() {
                None => rsx! {
                    Card {
                        ProgressBar { label: "Asking the phone" }
                    }
                },
                Some(Ok(names)) if names.is_empty() => rsx! {
                    Card {
                        p { class: "muted", "There are no folders in here." }
                    }
                },
                Some(Ok(names)) => rsx! {
                    Card {
                        LinkList {
                            names: names.clone(),
                            on_open: move |name: String| {
                                let inside = adb::join(&folder.peek(), &name);
                                folder.set(inside);
                            },
                        }
                    }
                },
                Some(Err(error)) => rsx! {
                    Notice { tone: Tone::Error, "{error}" }
                    div {
                        Button { label: "Try again", on_click: move |_| listing.restart() }
                    }
                },
            }
        }
    }
}

/// The folders inside `folder`. The error is worded for the user.
async fn subfolders(folder: String) -> Result<Vec<String>, String> {
    ask_phone(move |adb| {
        adb.subfolders(&folder)
            .map_err(|error| format!("This folder could not be opened: {error}"))
    })
    .await
}
