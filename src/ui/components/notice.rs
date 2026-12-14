use dioxus::prelude::*;

#[derive(Clone, Copy, PartialEq)]
pub enum Tone {
    Success,
    Warning,
    Error,
}

impl Tone {
    fn class(self) -> &'static str {
        match self {
            Self::Success => "notice success",
            Self::Warning => "notice warning",
            Self::Error => "notice error",
        }
    }
}

/// A message that should stand out.
#[component]
pub fn Notice(tone: Tone, children: Element) -> Element {
    rsx! {
        div { class: tone.class(), role: "status", {children} }
    }
}
