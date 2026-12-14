# Technical design

Status: step 1 of the [build order](#build-order) is done. Nothing has been run against a real phone yet.

| File | Purpose |
| --- | --- |
| `src/media.rs` | Which files count as photos and videos |
| `src/phone.rs` | The phone listing command, and reading its output |
| `src/drive.rs` | Scanning the backup folder, and the limits of each drive format |
| `src/plan.rs` | Deciding what to copy, following the matching rules |

Run the tests with `cargo test`.

## Stack

| Part | Choice |
| --- | --- |
| App and UI | Rust + Dioxus 0.7 (desktop) |
| Reading from the phone | `adb` over USB |
| Drive folder picker | `rfd` (native dialog) |
| Phone folder picker | Small in-app browser, listing folders through `adb` |

### Why adb instead of rsync

rsync needs either a normal folder or an rsync program at the other end. An Android phone offers neither over USB: it appears through MTP, a file-transfer protocol that desktops only imitate as a folder.

| Option | For | Against |
| --- | --- | --- |
| **adb** (chosen) | Reliable listing with sizes and dates; `adb pull -a` keeps dates | USB debugging must be enabled |
| rsync over an MTP mount | No phone setup beyond choosing "File transfer" | Often slow; mounts can drop; dates may be unreliable |
| rsync over SSH (e.g. Termux) | True rsync, works over Wi-Fi | Most phone setup |

rsync's main strength, sending only the changed parts of a file, also adds little here, since photos and videos are mostly new files copied once.

## Backup process

1. **Check** that one authorised phone is connected and the destination is writable.
2. **Scan** both folders for path, size and modified date.
3. **Plan** the copies using the rules below, then show the count and total size. Stop if there is not enough free space.
4. **Copy** each file to a temporary `.part` name and flush it to the drive.
5. **Verify** by comparing SHA-256 checksums of the phone file and the copy, then rename it without overwriting. Record the result.
6. **Report** files copied, skipped, unverified and failed. One failure does not stop the rest.

Progress comes from completed bytes plus the current size of the `.part` file.

## Matching rules

Files are matched by path relative to the chosen folders.

- **Path missing on the drive:** copy.
- **Same path and size:** skip.
- **Same path, different size:** copy as `name (2).jpg`, `name (3).jpg` and so on. If one of those already has the same size, skip.

Skipped files are matched by size only, which is fast but could miss a damaged copy or an edit that leaves the size unchanged. Skipped files with no recorded checksum, or whose size or date has changed since, are therefore verified once before being reported as backed up. If the checksums differ, treat them as different files and keep both.

## Deletion

The app has no delete feature, on the phone or the drive. The user deletes in the Google Photos app, which also removes the cloud copy. Deleting through `adb` would bypass Google Photos and could leave the cloud copy in place.

Because the user may delete the originals after a backup, the summary must never report a file as backed up unless its checksum has been verified.

Google's documentation: [deleting items](https://support.google.com/photos/answer/6128858?hl=en&co=GENIE.Platform%3DAndroid), [Free up space](https://support.google.com/photos/answer/6128843?hl=en&co=GENIE.Platform%3DAndroid), [storage and trash](https://support.google.com/drive/answer/6374270).

## Details to handle

- **Drive not mounted:** remember the drive's UUID along with the folder. Otherwise a backup could silently fill the computer's own disk.
- **Photo types:** JPEG, PNG, HEIC/HEIF, WebP, GIF, AVIF, BMP, TIFF and raw (DNG), ignoring case.
- **Video types:** MP4, M4V, MOV, 3GP, 3G2, MKV, WebM, AVI, MPEG and MTS/M2TS, ignoring case.
- **Other types:** list them in the summary, so the user does not delete them thinking they were backed up.
- **Large videos:** FAT32 drives cannot hold files of 4 GB or more. Detect this in the preview and warn before copying.
- **Skip** thumbnails and Android's `.trashed-*` and `.pending-*` files.
- **File names:** quote phone paths safely. FAT and exFAT drives ignore case and reject some characters, so number names that clash and report names the drive would reject.
- **Leftover `.part` files:** remove only those the app created.
- **Phone states:** give a clear message for not connected, not authorised, and more than one phone.

## Build order

1. ~~Scan and plan logic, with tests that need no phone~~ (done)
2. Copying through adb, tested on a real phone and drive. Includes detecting the drive's format and free space, and re-planning files whose checksums differ
3. Dioxus UI: folder pickers, preview, progress, summary
4. Packaging as a desktop app
