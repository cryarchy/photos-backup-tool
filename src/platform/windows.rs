use std::fs::File;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::ptr::null_mut;

use windows_sys::Win32::Storage::FileSystem::{
    GetDiskFreeSpaceExW, GetVolumeInformationW, GetVolumePathNameW, MOVEFILE_WRITE_THROUGH,
    MoveFileExW,
};
use windows_sys::core::BOOL;

/// The longest path that Windows supports.
const MAX_PATH_LENGTH: usize = 32_768;

pub fn free_space(folder: &Path) -> io::Result<u64> {
    let folder = wide(folder);
    let mut free = 0;
    // SAFETY: `folder` ends with a zero, and the unused results may be null.
    check(unsafe { GetDiskFreeSpaceExW(folder.as_ptr(), &mut free, null_mut(), null_mut()) })?;
    Ok(free)
}

pub fn filesystem(folder: &Path) -> io::Result<String> {
    let volume = volume(folder)?;
    let mut name = [0; 64];
    // SAFETY: `volume` ends with a zero, `name` is as long as stated, and the
    // unused results may be null.
    check(unsafe {
        GetVolumeInformationW(
            volume.as_ptr(),
            null_mut(),
            0,
            null_mut(),
            null_mut(),
            null_mut(),
            name.as_mut_ptr(),
            name.len() as u32,
        )
    })?;
    let length = name.iter().position(|&c| c == 0).unwrap_or(name.len());
    Ok(String::from_utf16_lossy(&name[..length]))
}

/// Windows has no simple way to do this for a single file, so a copy may be
/// checked against memory instead of the drive.
pub fn forget_cached(_file: &File) {}

pub fn rename_without_replacing(from: &Path, to: &Path) -> io::Result<()> {
    let (from, to) = (wide(from), wide(to));
    // SAFETY: both paths end with a zero.
    check(unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), MOVEFILE_WRITE_THROUGH) })
}

/// Nothing to do: `rename_without_replacing` already waits for the drive.
pub fn save_names(_folder: &Path) -> io::Result<()> {
    Ok(())
}

/// The root of the drive holding `folder`, ending with a zero.
fn volume(folder: &Path) -> io::Result<Vec<u16>> {
    let folder = wide(folder);
    let mut volume = vec![0; MAX_PATH_LENGTH];
    // SAFETY: `folder` ends with a zero, and `volume` is as long as stated.
    check(unsafe {
        GetVolumePathNameW(folder.as_ptr(), volume.as_mut_ptr(), volume.len() as u32)
    })?;
    Ok(volume)
}

fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain([0]).collect()
}

fn check(result: BOOL) -> io::Result<()> {
    if result == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

pub fn without_window(command: &mut std::process::Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(CREATE_NO_WINDOW);
}
