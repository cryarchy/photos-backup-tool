use dioxus::prelude::*;

/// Long lists would make the window slow.
const MAX_SHOWN: usize = 500;

/// A list of names, each of which can be opened.
#[component]
pub fn LinkList(names: Vec<String>, on_open: EventHandler<String>) -> Element {
    let hidden = names.len().saturating_sub(MAX_SHOWN);
    rsx! {
        ul { class: "link-list",
            for name in names.into_iter().take(MAX_SHOWN) {
                li {
                    button {
                        r#type: "button",
                        onclick: {
                            let name = name.clone();
                            move |_| on_open.call(name.clone())
                        },
                        "{name}"
                    }
                }
            }
            if hidden > 0 {
                li { class: "muted", "…and {hidden} more" }
            }
        }
    }
}
