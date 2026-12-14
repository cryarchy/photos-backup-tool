use dioxus::prelude::*;

use crate::ui::components::Button;

/// Can be used once, and then shows that the app is stopping.
#[component]
pub fn CancelButton(on_cancel: EventHandler) -> Element {
    let mut cancelling = use_signal(|| false);
    rsx! {
        Button {
            label: if cancelling() { "Cancelling…" } else { "Cancel" },
            disabled: cancelling(),
            on_click: move |_| {
                cancelling.set(true);
                on_cancel.call(());
            },
        }
    }
}
