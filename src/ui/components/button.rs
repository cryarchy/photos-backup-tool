use dioxus::prelude::*;

#[derive(Clone, Copy, PartialEq, Default)]
pub enum ButtonKind {
    /// The main action on a screen.
    Primary,
    #[default]
    Secondary,
}

impl ButtonKind {
    fn class(self) -> &'static str {
        match self {
            Self::Primary => "button primary",
            Self::Secondary => "button",
        }
    }
}

#[component]
pub fn Button(
    label: String,
    #[props(default)] kind: ButtonKind,
    #[props(default)] disabled: bool,
    on_click: EventHandler,
) -> Element {
    rsx! {
        button {
            class: kind.class(),
            r#type: "button",
            disabled,
            onclick: move |_| on_click.call(()),
            "{label}"
        }
    }
}
