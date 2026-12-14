use dioxus::prelude::*;

/// Shows the steps of a process: those done, the current one and those to come.
#[component]
pub fn StepList(steps: Vec<&'static str>, current: usize) -> Element {
    rsx! {
        ol { class: "steps",
            for (index , step) in steps.into_iter().enumerate() {
                li {
                    class: class(index, current),
                    aria_current: (index == current).then_some("step"),
                    "{index + 1}. {step}"
                }
            }
        }
    }
}

fn class(index: usize, current: usize) -> &'static str {
    match index.cmp(&current) {
        std::cmp::Ordering::Less => "step done",
        std::cmp::Ordering::Equal => "step current",
        std::cmp::Ordering::Greater => "step",
    }
}
