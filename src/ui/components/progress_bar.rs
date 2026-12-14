use dioxus::prelude::*;

/// Shows how much is done, or only that something is happening if `percent` is
/// not given.
#[component]
pub fn ProgressBar(label: String, percent: Option<f64>) -> Element {
    let (class, width) = match percent {
        Some(percent) => ("progress", format!("{percent:.1}%")),
        None => ("progress busy", String::new()),
    };
    rsx! {
        div {
            class,
            role: "progressbar",
            aria_label: label,
            aria_valuenow: percent.map(|percent| format!("{percent:.0}")),
            div { class: "progress-fill", width }
        }
    }
}
