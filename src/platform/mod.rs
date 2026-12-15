//! Everything that depends on the operating system. Each system's module offers
//! the same functions:
//!
//! - `free_space`: free bytes on the drive holding a folder
//! - `filesystem`: the format of the drive holding a folder
//! - `forget_cached`: makes the next read of a file come from the drive
//! - `rename_without_replacing`: moves a file, failing if the new name is taken
//! - `save_names`: makes sure that moved files have reached the drive
//! - `without_window`: keeps a helper program from opening a window

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn moves_files_without_replacing_any() {
        let dir = tempfile::tempdir().unwrap();
        let (from, to) = (dir.path().join("from"), dir.path().join("to"));
        fs::write(&from, "new").unwrap();
        rename_without_replacing(&from, &to).unwrap();
        assert_eq!(fs::read_to_string(&to).unwrap(), "new");

        fs::write(&from, "newer").unwrap();
        assert!(rename_without_replacing(&from, &to).is_err());
        assert_eq!(fs::read_to_string(&to).unwrap(), "new");
        assert!(from.exists());
    }

    #[test]
    fn describes_the_drive() {
        let dir = tempfile::tempdir().unwrap();
        assert!(free_space(dir.path()).unwrap() > 0);
        assert!(!filesystem(dir.path()).unwrap().is_empty());
        save_names(dir.path()).unwrap();
    }
}
