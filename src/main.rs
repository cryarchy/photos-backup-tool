// Without this, Windows opens a terminal next to the app.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ui;

fn main() {
    ui::launch();
}
