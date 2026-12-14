use dioxus::prelude::*;

/// A bordered box that groups related content.
#[component]
pub fn Card(children: Element) -> Element {
    rsx! {
        div { class: "card", {children} }
    }
}
