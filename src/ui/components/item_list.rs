use dioxus::prelude::*;

use super::Card;

/// Long lists would make the window slow.
const MAX_SHOWN: usize = 200;

#[derive(Clone, PartialEq)]
pub struct Item {
    pub title: String,
    pub detail: Option<String>,
}

/// A list that opens when its heading is clicked. Shows nothing if it is empty.
#[component]
pub fn ItemList(heading: String, items: Vec<Item>, #[props(default)] open: bool) -> Element {
    if items.is_empty() {
        return rsx! {};
    }
    let hidden = items.len().saturating_sub(MAX_SHOWN);
    rsx! {
        Card {
            details { class: "item-list", open,
                summary { "{heading}" }
                ul {
                    for item in items.into_iter().take(MAX_SHOWN) {
                        ListItem { item }
                    }
                    if hidden > 0 {
                        li { class: "muted", "…and {hidden} more" }
                    }
                }
            }
        }
    }
}

#[component]
fn ListItem(item: Item) -> Element {
    rsx! {
        li {
            p { "{item.title}" }
            if let Some(detail) = item.detail {
                p { class: "muted small", "{detail}" }
            }
        }
    }
}
