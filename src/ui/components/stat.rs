use dioxus::prelude::*;

use super::Card;

/// A row of `Stat`s.
#[component]
pub fn Stats(children: Element) -> Element {
    rsx! {
        div { class: "stats", {children} }
    }
}

/// One figure and what it means.
#[component]
pub fn Stat(value: String, label: String) -> Element {
    rsx! {
        Card {
            p { class: "stat-value", "{value}" }
            p { class: "muted", "{label}" }
        }
    }
}
