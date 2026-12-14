//! Asks the user for a folder.
//!
//! Uses GTK's own window, because it returns an ordinary path for a folder on a
//! phone. The desktop "portal" window may return an `mtp://` address instead.

use std::path::PathBuf;

use dioxus::desktop::tao::platform::unix::WindowExtUnix;
use dioxus::desktop::window;
use gtk::prelude::*;
use gtk::{FileChooserAction, FileChooserDialog, ResponseType};

/// Returns nothing if the user cancels.
pub async fn choose(title: &str, start: Option<PathBuf>) -> Option<PathBuf> {
    let dialog = FileChooserDialog::new(
        Some(title),
        Some(window().gtk_window()),
        FileChooserAction::SelectFolder,
    );
    dialog.add_button("Cancel", ResponseType::Cancel);
    dialog.add_button("Choose", ResponseType::Accept);
    dialog.set_default_response(ResponseType::Accept);
    if let Some(start) = start {
        dialog.set_current_folder(start);
    }
    let response = dialog.run_future().await;
    let folder = dialog.filename();
    dialog.close();
    folder.filter(|_| response == ResponseType::Accept)
}
