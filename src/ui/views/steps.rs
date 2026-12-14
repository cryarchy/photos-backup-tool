use dioxus::prelude::*;

use crate::ui::components::StepList;

/// The steps of a backup, in order.
#[derive(Clone, Copy, PartialEq)]
pub enum Step {
    Find,
    Check,
    Copy,
}

/// Shows which step the backup has reached.
#[component]
pub fn BackupSteps(current: Step) -> Element {
    rsx! {
        StepList {
            steps: vec!["Find files", "Check existing copies", "Copy new files"],
            current: current as usize,
        }
    }
}
