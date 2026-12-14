//! Remembers the chosen folders between runs.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub phone_folder: Option<PathBuf>,
    pub backup_folder: Option<PathBuf>,
}

impl Settings {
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
            backup_folder: None,
        };
        settings.save_to(&path).unwrap();
        assert_eq!(Settings::load_from(&path), settings);
        fs::write(&path, "damaged").unwrap();
        assert_eq!(Settings::load_from(&path), Settings::default());
    }
}
