//! Lists of files that appear on more than one screen.

use dioxus::prelude::*;
use photos_backup_tool::{Problem, format};

use crate::ui::components::{Item, ItemList};

/// Files that cannot be, or were not, backed up.
#[component]
pub fn ProblemList(problems: Vec<Problem>) -> Element {
    let heading = format!("{} not backed up", format::count(problems.len(), "item"));
    let items: Vec<_> = problems
        .into_iter()
        .map(|problem| Item {
            title: problem.path,
            detail: Some(problem.reason),
        })
        .collect();
    rsx! {
        ItemList { heading, items, open: true }
    }
}

/// Files left out because they are not photos or videos.
#[component]
pub fn IgnoredList(paths: Vec<String>) -> Element {
    let heading = format!(
        "{} left out (not a supported photo or video)",
        format::count(paths.len(), "other file")
    );
    let items: Vec<_> = paths
        .into_iter()
        .map(|title| Item {
            title,
            detail: None,
        })
        .collect();
    rsx! {
        ItemList { heading, items }
    }
}
