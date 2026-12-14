use dioxus::prelude::*;

use super::{Button, Card};

/// Shows the chosen folder, with a button to choose another.
#[component]
pub fn FolderField(
    label: String,
    hint: String,
    value: Option<String>,
    on_choose: EventHandler,
) -> Element {
    let button = if value.is_some() {
        "Change…"
    } else {
        "Choose…"
    };
    rsx! {
        Card {
            div { class: "folder-field",
                div { class: "folder-field-text",
                    p { class: "folder-field-label", "{label}" }
                    match value {
                        Some(value) => rsx! {
                            p { class: "folder-field-value", "{value}" }
                        },
                        None => rsx! {
                            p { class: "muted", "No folder chosen" }
                        },
                    }
                    p { class: "muted small", "{hint}" }
                }
                Button { label: button, on_click: on_choose }
            }
        }
    }
}
