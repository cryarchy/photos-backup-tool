//! Makes the window disappear as soon as it is closed.
//!
//! The system cannot fully end a program while it waits for a phone that has
//! stopped answering. Without this, its window would stay on the screen, frozen,
//! until the phone is unplugged.

use dioxus::desktop::tao::event::{Event, WindowEvent};
use dioxus::desktop::{use_wry_event_handler, window};

pub fn use_hide_on_close() {
    use_wry_event_handler(|event, _| {
        if let Event::WindowEvent {
            event: WindowEvent::CloseRequested,
            ..
        } = event
        {
            hide();
        }
    });
}

#[cfg(target_os = "linux")]
fn hide() {
    use dioxus::desktop::tao::platform::unix::WindowExtUnix;
    use gtk::prelude::*;

    let window = window();
    let window = window.gtk_window();
    window.hide();
    // Make sure that it happens before the program ends.
    window.display().sync();
}

#[cfg(windows)]
fn hide() {
    window().set_visible(false);
}
