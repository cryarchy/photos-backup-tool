# Photos Backup Tool

A simple desktop app that copies the photos and videos on your Android phone to an external drive, so you don't have to pay for cloud storage.

> **Status:** The app works on Linux. On Windows, phones can only be reached with USB debugging (see below), which has not been tried there yet.

## Download

Get the latest version from the [Releases page](https://github.com/cryarchy/photos-backup-tool/releases).

| System | File | How to use it |
| --- | --- | --- |
| Linux | `.AppImage` | Allow it to run as a program (in its file properties), then open it |
| Windows | `.msi` | Installs the app |
| Windows | `.exe` | Runs without installing |

Windows may warn that the app is from an unknown publisher, because the files are not signed.

## How it works

1. Connect your phone and external drive to the computer.
2. Choose how to reach the phone (see [Two ways to connect](#two-ways-to-connect)).
3. Choose the phone folder to back up, such as the camera folder.
4. Choose the backup folder on the external drive.
5. Click **Back up** and watch the progress.

The app remembers your choices for next time.

## Two ways to connect

| | File transfer | USB debugging |
| --- | --- | --- |
| On the phone | Choose **File transfer** in the USB notification | Turn on **USB debugging** in Developer options, and tap **Allow** when asked |
| On the computer | Nothing extra | Android's `adb` program (on Linux: `sudo apt install adb`; on Windows: Google's SDK Platform-Tools) |
| Speed | Slower | Faster |
| Very large folders (tens of thousands of files) | May stop responding | Reliable |
| Access the computer gets | Your shared files only | Full control of the phone, while it is on |

With USB debugging, the app tests the connection first and only lets you continue once the phone answers. **Turn USB debugging off again when you are done.**

## What happens to your photos and videos

| Situation | Result |
| --- | --- |
| On the phone, not on the drive | Copied to the drive |
| On both | Skipped |
| On the drive, no longer on the phone | Kept on the drive |
| Same name, but a different size (e.g. edited) | Both versions are kept |
| Not a supported photo or video type | Not copied, but listed in the summary |

**The app never deletes or changes anything on your phone, and never deletes or replaces a photo or video on your drive.** Deleting is always done by you, on the phone.

## Freeing up Google storage

Once a backup is finished, you can delete items from your phone and your Google account together:

1. Check that the app's summary shows **no failures**, and open a few items on the drive.
2. On your phone, delete the items in the **Google Photos** app. With backup turned on, this removes them from both the phone and your Google account.
3. Empty the trash in Google Photos. Items in the trash still count towards your storage until you do, but emptying it is permanent.

Take care with these:

- **Don't use "Free up space"** in Google Photos. It only clears the phone and leaves the Google copies, which still use your storage.
- **Other gallery apps** may not remove the Google copy.
- **Files saved in Google Drive itself** are separate from Google Photos. Delete those in the Drive app.

## Features

**First version**

- Folder selection for both the phone and the drive
- Photos and videos
- A preview of how many items will be copied, and the space they need
- Copy progress, with a cancel button
- Original dates and subfolders preserved
- Safe to interrupt: run it again and it picks up the remaining items
- A check that each copy matches the original
- A summary at the end, listing anything that could not be copied or checked

**Possible later additions**

- Backup over Wi-Fi
- Finding duplicate photos

## What you need

- A computer with Linux, or Windows with USB debugging (see the note above)
- An Android phone and a USB cable
- An external drive with enough free space
- **File transfer** chosen on the phone each time you connect it, or USB debugging turned on. No app is needed on the phone.

## Good to know

- Photos from apps such as WhatsApp and Telegram are usually not in `DCIM`. Back up each app's folder separately, into its own backup folder. WhatsApp keeps them in `Android/media/com.whatsapp/WhatsApp/Media`.
- If the phone stops responding, unplug it, connect it again, and run the backup again. It continues where it left off.
- The app keeps a small hidden folder, `.photos-backup-tool`, in your backup folder to remember which copies it has checked. Deleting it is harmless, but the next backup will take longer.
- The drive becomes your only copy of anything you delete from your phone and Google. Keep a second copy of whatever you can't afford to lose.
- If you delete a photo from the drive but it is still on the phone, the next backup copies it again.
- If you move or rename a photo on the phone, it is copied again as a new photo.
- Items stored only in Google Photos, and no longer on the phone, are **not** backed up. Download them to the phone before deleting them.

## More detail

See the [technical design](docs/technical-design.md) for the tools used and why.
