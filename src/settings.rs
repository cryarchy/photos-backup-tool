//! Remembers the chosen folders between runs.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::phone::PhoneFolder;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub phone_folder: Option<PathBuf>,
    pub backup_folder: Option<PathBuf>,
    /// Reach the phone by USB debugging instead of "File transfer".
    pub usb_debugging: bool,
    /// The phone folder when USB debugging is used, such as `/sdcard/DCIM`.
    pub phone_path: Option<String>,
}

impl Settings {
    /// The phone folder for the chosen way of connecting.
    pub fn phone(&self) -> Option<PhoneFolder> {
        if self.usb_debugging {
            self.phone_path.clone().map(PhoneFolder::UsbDebugging)
        } else {
            self.phone_folder.clone().map(PhoneFolder::Shared)
        }
    }

    /// Missing or damaged settings are treated as empty.
    pub fn load() -> Self {
        default_path().map_or_else(Self::default, |path| Self::load_from(&path))
    }

    pub fn save(&self) -> io::Result<()> {
        let path = default_path().ok_or_else(|| io::Error::other("No settings folder"))?;
        self.save_to(&path)
    }

    fn load_from(path: &Path) -> Self {
        fs::read(path)
            .ok()
            .and_then(|data| serde_json::from_slice(&data).ok())
            .unwrap_or_default()
    }

    fn save_to(&self, path: &Path) -> io::Result<()> {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::write(path, serde_json::to_vec_pretty(self)?)
    }
}

fn default_path() -> Option<PathBuf> {
    Some(
        dirs::config_dir()?
            .join("photos-backup-tool")
            .join("settings.json"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remembers_folders() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("new/settings.json");
        assert_eq!(Settings::load_from(&path), Settings::default());
        let settings = Settings {
            phone_folder: Some("/phone/DCIM".into()),
            usb_debugging: true,
            phone_path: Some("/sdcard/DCIM".into()),
            ..Default::default()
        };
        assert_eq!(
            settings.phone(),
            Some(PhoneFolder::UsbDebugging("/sdcard/DCIM".into()))
        );
        settings.save_to(&path).unwrap();
        assert_eq!(Settings::load_from(&path), settings);
        fs::write(&path, "damaged").unwrap();
        assert_eq!(Settings::load_from(&path), Settings::default());
    }
}
