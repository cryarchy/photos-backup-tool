//! The app's window.
//!
//! - `components`: small building blocks that know nothing about backups.
//! - `views`: one per screen, composed from components. They are given what to
//!   show and report what the user did.
//! - `worker`: runs the slow work in the background and decides which screen is next.
//! - `closing`: makes the window disappear at once when it is closed.
//! - `app`: connects the views to the worker and the settings.

mod app;
mod closing;
mod components;
mod folder_dialog;
mod theme;
mod views;
mod worker;

use dioxus::desktop::{Config, LogicalSize, WindowBuilder};
use dioxus::prelude::LaunchBuilder;

pub fn launch() {
    let window = WindowBuilder::new()
        .with_title("Photos Backup")
        .with_inner_size(LogicalSize::new(720.0, 640.0))
        .with_min_inner_size(LogicalSize::new(480.0, 480.0));
    let config = Config::new()
        .with_window(window)
        .with_menu(None)
        .with_disable_context_menu(true)
        .with_custom_head(theme::head());
    LaunchBuilder::desktop().with_cfg(config).launch(app::App);
}
