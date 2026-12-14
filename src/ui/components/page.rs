use dioxus::prelude::*;

/// The frame shared by every screen: a heading, content that scrolls, and a row
/// of buttons that stays in view.
#[component]
pub fn Page(
    title: String,
    subtitle: Option<String>,
    actions: Option<Element>,
    children: Element,
) -> Element {
    rsx! {
        main { class: "page",
            header { class: "page-header",
                h1 { class: "page-title", "{title}" }
                if let Some(subtitle) = subtitle {
                    p { class: "page-subtitle", "{subtitle}" }
                }
            }
            div { class: "page-content", {children} }
            if let Some(actions) = actions {
                footer { class: "page-actions", {actions} }
            }
        }
    }
}
