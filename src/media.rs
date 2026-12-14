//! Decides which files on the phone should be backed up.

const PHOTO_EXTENSIONS: &[&str] = &[
    "jpg", "jpeg", "png", "heic", "heif", "webp", "gif", "avif", "dng", "bmp", "tif", "tiff",
];
const VIDEO_EXTENSIONS: &[&str] = &[
    "mp4", "mov", "3gp", "3g2", "mkv", "webm", "m4v", "avi", "mpg", "mpeg", "mts", "m2ts",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A photo or video to back up.
    Media,
    /// Thumbnails, and files Android has trashed or not finished writing.
    System,
    /// Anything else. Reported, so an unsupported format is never missed silently.
    Other,
}

pub fn classify(path: &str) -> Kind {
    let (folders, name) = path.rsplit_once('/').unwrap_or(("", path));
    if name.starts_with(".trashed-")
        || name.starts_with(".pending-")
        || folders
            .split('/')
            .any(|f| f.eq_ignore_ascii_case(".thumbnails"))
    {
        return Kind::System;
    }
    let extension = match name.rsplit_once('.') {
        Some((_, extension)) => extension.to_ascii_lowercase(),
        None => return Kind::Other,
    };
    if PHOTO_EXTENSIONS.contains(&extension.as_str())
        || VIDEO_EXTENSIONS.contains(&extension.as_str())
    {
        Kind::Media
    } else {
        Kind::Other
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_photos_and_videos_in_any_case() {
        for path in [
            "a.jpg",
            "Camera/IMG_1.JPG",
            "x/y.HeIc",
            "clip.mp4",
            "my.trip.mov",
        ] {
            assert_eq!(classify(path), Kind::Media, "{path}");
        }
    }

    #[test]
    fn skips_system_files() {
        for path in [
            ".thumbnails/1.jpg",
            "Camera/.Thumbnails/1.jpg",
            "Camera/.trashed-1700000000-IMG_1.jpg",
            ".pending-1700000000-VID.mp4",
        ] {
            assert_eq!(classify(path), Kind::System, "{path}");
        }
    }

    #[test]
    fn flags_everything_else_as_other() {
        for path in ["notes.txt", "jpg", "folder.jpg/readme", "song.mp3"] {
            assert_eq!(classify(path), Kind::Other, "{path}");
        }
    }
}
