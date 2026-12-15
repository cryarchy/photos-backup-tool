# Technical design

Status: steps 1 to 3 of the [build order](#build-order) are done.

## Structure

Each module hides one decision, so that it can change without affecting the rest. Larger pieces are composed from smaller ones.

**Backup logic** (`src/`, a library that knows nothing about the window)

| Module | What it hides |
| --- | --- |
| `job` | The way in: prepare a backup, preview it, run it |
| `backup` | The order of the steps, and what stops a backup |
| `plan` | The matching rules |
| `copier` | How one file is copied safely |
| `checksum` | How files are read and compared |
| `records` | How checked copies are remembered |
| `patience` | How to wait for a device that may never answer |
| `phone_file` | How a file is read from the phone without waiting forever |
| `progress` | How progress is counted |
| `scan` | How a folder is listed |
| `phone`, `media` | Where the phone is found, and which files count as photos and videos |
| `adb` | How the phone is reached with USB debugging |
| `drive` | The drive's free space, format and limits |
| `app_folder`, `settings` | Where the app keeps its own files |
| `platform` | Everything that differs between Linux and Windows |
| `failure`, `format` | Which errors stop a backup, and how sizes and counts are written |

**Window** (`src/ui/`)

| Part | Role |
| --- | --- |
| `components/` | Small building blocks, such as `Button`, `Card` and `ProgressBar`, that know nothing about backups |
| `views/` | One per screen, composed from components. Given what to show, and report what the user did |
| `worker` | Runs slow work in the background, and decides which screen is next |
| `app` | Connects the views to the worker and the settings |
| `theme.css` | The only place where colours, spacing and text sizes are defined, for light and dark |

Run the app with `cargo run --release`, and the tests with `cargo test`.

## Stack

| Part | Choice |
| --- | --- |
| App and UI | Rust + Dioxus 0.7 (desktop) |
| Reading from the phone | USB file transfer (MTP), through the folder the desktop provides; or, if the user chooses, adb (USB debugging) |
| Copying and checking | Rust |
| Folder pickers | GTK's folder window on Linux, as it returns ordinary paths for phone folders. `rfd` on Windows |

### File transfer or adb

Both were tried with the same 41 files (187 MB) on one phone running Android 11. Contents, sizes and dates were correct with both.

| | File transfer (MTP) | adb |
| --- | --- | --- |
| Listing 794 files | 3.3 s | 0.3 s |
| Copying | 9.9 s (rsync) | 5.3 s |
| Phone setup | Choose "File transfer" when connecting | Turn on USB debugging |
| Access given to the computer | Shared files only | Files, apps and control of the phone |

adb is faster, but any program running as the user could use an approved adb connection to control the phone. File transfer is the default for that reason.

File transfer proved unreliable with very large folders: one phone failed to list a WhatsApp folder of 52,000 pictures, and once stopped answering until it was reconnected. So the user can choose USB debugging instead:

- The app runs the system's `adb` program (found on the PATH, beside the app, in the Android SDK, or named by `PHOTOS_BACKUP_ADB`). It is not bundled.
- The setup screen tests the connection, and nothing can start until the phone answers. The phone folder is chosen in the app's own browser, as there is no folder on the computer to pick.
- Listing runs `find … -exec stat -c '%s %Y %n'` on the phone. Each file is read with `cat` through `adb shell -T`, which passes the contents unchanged and reports failures by its exit status. The usual checks still apply: the size must match, and the copy is read back from the drive.
- A stuck request can be ended by stopping its `adb` process.
- The summary reminds the user to turn USB debugging off again.
- `tests/support/fake-adb` stands in for adb in the tests, running the phone's commands on a local folder.

On GNOME-based desktops, including Cinnamon, the phone appears as a folder under `/run/user/<id>/gvfs/`.

### Why not rsync

The app needs checks that rsync does not make on its own: reading each copy back from the drive, and giving it its final name only once it matches. rsync's main strength, sending only the changed parts of a file, adds little when photos and videos are mostly new files copied once.

## Windows

The app builds and its tests run on Windows. A phone can be backed up there with USB debugging, once Google's SDK Platform-Tools are installed; this has not been tried with a real phone yet. File transfer does not work there: Linux desktops make a phone's files available as an ordinary folder. Windows only offers them to programs through a separate interface, Windows Portable Devices (WPD), and its folder window will not return a phone folder.

To support phones, `scan` and `checksum` would need to read through WPD when the source is a phone, and the app would need its own phone folder picker. This needs testing with a real phone on a Windows computer.

Copies on Windows may also be checked against memory instead of the drive, as Windows has no simple way to clear one file from its cache.

## Building and releasing

| Workflow | When | What it does |
| --- | --- | --- |
| `check.yml` | Every push to `main` and every pull request | Formatting, lint and tests on Linux and Windows, then builds the packages |
| `package.yml` | Used by the other two | Builds the AppImage, MSI and standalone exe, and makes sure that the app starts |
| `release.yml` | When a version tag is pushed | Builds the packages and publishes them with checksums |

To release a version:

1. Change `version` in `Cargo.toml`, run `cargo check` to update `Cargo.lock`, then commit and push.
2. Wait for the checks to pass.
3. Push a matching tag: `git tag v0.1.0 && git push origin v0.1.0`.

To build an AppImage locally: `dx bundle --release --desktop --package-types appimage`.

## Backup process

1. **Scan** both folders for path, size and modified date.
2. **Plan** the copies using the rules below, and show a preview.
3. **Check** any same-sized files already on the drive that have not been checked before, by comparing SHA-256 checksums.
4. **Stop** if there is not enough free space.
5. **Copy** each file to a temporary file, calculating its checksum on the way, and flush it to the drive.
6. **Verify** by reading the temporary file back from the drive and comparing checksums, then move it into place without replacing anything.
7. **Report** files copied, already there and failed. One failure does not stop the rest, but a disconnected phone or drive does.

The phone is read only once per file. Errors on the USB link itself are left to USB's own error detection, plus a check that the whole file arrived.

The temporary file and the record of checked copies are kept in `.photos-backup-tool` inside the backup folder. A record is trusted only while the size and date of both files stay the same. The record is also locked during a backup, so that two cannot run at once.

## Matching rules

Files are matched by path relative to the chosen folders.

- **Path missing on the drive:** copy.
- **Same path and size:** skip.
- **Same path, different size:** copy as `name (2).jpg`, `name (3).jpg` and so on. If one of those already has the same size, skip.

Skipped files are matched by size only, which is fast but could miss a damaged copy or an edit that leaves the size unchanged. Skipped files that have no record of being checked, or whose size or date has changed since, are therefore compared in full before being reported as backed up. If the checksums differ, treat them as different files and keep both.

## Deletion

The app has no delete feature, on the phone or the drive. The user deletes in the Google Photos app, which also removes the cloud copy. Deleting the files directly would bypass Google Photos and could leave the cloud copy in place.

Because the user may delete the originals after a backup, the summary must never report a file as backed up unless its checksum has been verified.

Google's documentation: [deleting items](https://support.google.com/photos/answer/6128858?hl=en&co=GENIE.Platform%3DAndroid), [Free up space](https://support.google.com/photos/answer/6128843?hl=en&co=GENIE.Platform%3DAndroid), [storage and trash](https://support.google.com/drive/answer/6374270).

## Details to handle

- **Drive not mounted:** never create the backup folder itself, so that a missing drive is an error and the backup cannot fill the computer's own disk.
- **Photo types:** JPEG, PNG, HEIC/HEIF, WebP, GIF, AVIF, BMP, TIFF and raw (DNG), ignoring case.
- **Video types:** MP4, M4V, MOV, 3GP, 3G2, MKV, WebM, AVI, MPEG and MTS/M2TS, ignoring case.
- **Other types:** list them in the summary, so the user does not delete them thinking they were backed up.
- **Large videos:** FAT32 drives cannot hold files of 4 GB or more. Detect this in the preview and warn before copying.
- **Skip** thumbnails and Android's `.trashed-*` and `.pending-*` files.
- **File names:** FAT and exFAT drives ignore case and reject some characters, so number names that clash and report names the drive would reject.
- **Phone states:** give a clear message when the phone is not connected, or is connected without file transfer turned on. A locked phone may show no files.
- **Phone stops answering:** file transfer can get stuck, and a request to a stuck phone can never be interrupted, not even by ending the program. All phone access therefore happens on helper threads that can be abandoned. The app gives up after 3 minutes without data while copying, or 15 minutes while listing, and the user can cancel at any time.
- **Very large folders:** a phone sends nothing until it has prepared the whole list. One real folder with 52,000 pictures took 2 to 6 minutes. So silence does not mean that the phone is stuck, and the window says which folder it is waiting for. The same phone also stopped answering for good after such a listing, with USB still connected; the cause is not known.
- **Interrupted connection:** still to be tested by unplugging a real phone and drive during a copy.

## Build order

1. ~~Scan and plan logic, with tests that need no phone~~ (done)
2. ~~Copying and checking, tested on a real phone and drive~~ (done)
3. ~~Dioxus UI: folder pickers, preview, progress, summary~~ (done)
4. ~~Packaging for Linux and Windows~~ (done)
5. Reading phones on Windows
