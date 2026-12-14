//! Asks the user for a folder.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::choose;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::choose;
