use dioxus::prelude::*;

#[derive(Clone, PartialEq)]
pub struct ChoiceOption {
    pub label: &'static str,
    pub detail: String,
}

/// Lets the user pick one of a few options.
#[component]
pub fn Choice(
    name: &'static str,
    options: Vec<ChoiceOption>,
    selected: usize,
    on_select: EventHandler<usize>,
) -> Element {
    rsx! {
        div { class: "choice", role: "radiogroup",
            for (index , option) in options.into_iter().enumerate() {
                label { class: "choice-option",
                    input {
                        r#type: "radio",
                        name,
                        checked: index == selected,
                        onchange: move |_| on_select.call(index),
                    }
                    span {
                        span { class: "choice-label", "{option.label}" }
                        span { class: "muted small", "{option.detail}" }
                    }
                }
            }
        }
    }
}
