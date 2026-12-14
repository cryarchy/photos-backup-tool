use std::path::PathBuf;

use dioxus::desktop::window;
use rfd::AsyncFileDialog;

/// Returns nothing if the user cancels.
pub async fn choose(title: &str, start: Option<PathBuf>) -> Option<PathBuf> {
    let mut dialog = AsyncFileDialog::new()
        .set_title(title)
        .set_parent(&window().window);
    if let Some(start) = start {
        dialog = dialog.set_directory(start);
    }
    let folder = dialog.pick_folder().await?;
    Some(folder.path().to_owned())
}
