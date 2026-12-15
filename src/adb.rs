//! Reaches the phone through USB debugging, with Android's `adb` tool.
//!
//! Every request runs a small command on the phone, so it can be stopped by
//! ending the `adb` process, unlike a request through "File transfer".

use std::env;
use std::io::{self, BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::thread;

use crate::platform;
use crate::scan::{Found, OnFound, Scan};
use crate::{FileEntry, Problem};

/// Where Android keeps the storage that the user sees.
pub const STORAGE: &str = "/sdcard";

/// Set this to the `adb` program to use instead of searching for it.
pub const PROGRAM_VARIABLE: &str = "PHOTOS_BACKUP_ADB";

/// One phone, connected with USB debugging turned on.
#[derive(Debug, Clone)]
pub struct Adb {
    program: PathBuf,
    serial: String,
}

impl Adb {
    /// Finds the one phone connected with USB debugging. The error is worded
    /// for the user.
    pub fn connect() -> Result<Self, String> {
        let program = find_program().ok_or_else(missing_program)?;
        let output = command(&program)
            .arg("devices")
            .stdin(Stdio::null())
            .output()
            .map_err(|error| format!("The “adb” program could not be started: {error}"))?;
        let devices = String::from_utf8_lossy(&output.stdout);
        let serial = choose_device(&devices)?;
        Ok(Self { program, serial })
    }

    /// Runs `script` on the phone.
    fn shell(&self, script: &str) -> Command {
        let mut command = command(&self.program);
        // -T: no terminal, so that file contents arrive unchanged.
        command.args(["-s", &self.serial, "shell", "-T", script]);
        command.stdin(Stdio::null());
        command
    }

    /// Runs `script` and returns what it printed, if it succeeded.
    fn output(&self, script: &str) -> io::Result<String> {
        let output = self.shell(script).output()?;
        if !output.status.success() {
            let message = String::from_utf8_lossy(&output.stderr);
            return Err(io::Error::other(first_line(&message, "The phone refused")));
        }
        Ok(String::from_utf8_lossy(&output.stdout).into())
    }

    /// The phone's model name. Shows that the phone answers.
    pub fn model(&self) -> io::Result<String> {
        let model = self.output("getprop ro.product.model")?;
        Ok(first_line(&model, "Android phone"))
    }

    /// Fails if the folder is missing or the phone does not answer.
    pub fn check_folder(&self, folder: &str) -> io::Result<()> {
        let found = self.output(&format!("test -d {} && echo yes", quote(folder)))?;
        match found.trim() {
            "yes" => Ok(()),
            _ => Err(io::Error::new(io::ErrorKind::NotFound, "Not found")),
        }
    }

    /// The names of the folders directly inside `folder`, sorted.
    pub fn subfolders(&self, folder: &str) -> io::Result<Vec<String>> {
        let script = format!(
            "cd {} && find . -mindepth 1 -maxdepth 1 -type d",
            quote(folder)
        );
        let mut names: Vec<String> = self
            .output(&script)?
            .lines()
            .filter_map(|line| line.strip_prefix("./"))
            .map(String::from)
            .collect();
        names.sort_by_key(|name| name.to_lowercase());
        Ok(names)
    }

    /// Lists every file under `folder`. Links are not followed.
    pub fn scan(&self, folder: &str, on_found: OnFound) -> io::Result<Scan> {
        self.check_folder(folder)?;
        let script = format!(
            "cd {} && find . -type f -exec stat -c '%s %Y %n' {{}} +",
            quote(folder)
        );
        let mut child = self
            .shell(&script)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let errors = child.stderr.take().map(|stderr| {
            thread::spawn(move || {
                BufReader::new(stderr)
                    .lines()
                    .map_while(Result::ok)
                    .collect()
            })
        });
        let mut scan = Scan::default();
        let stdout = child.stdout.take().expect("piped");
        for line in BufReader::new(stdout).split(b'\n') {
            add_line(&mut scan, &line?, on_found);
        }
        child.wait()?;
        let errors: Vec<String> = errors.and_then(|e| e.join().ok()).unwrap_or_default();
        scan.problems
            .extend(errors.iter().map(|line| problem(line)));
        Ok(scan)
    }

    /// Reads a file. The reader fails if the file could not be read completely.
    pub fn read(&self, path: &str) -> io::Result<PhoneReader> {
        let mut child = self
            .shell(&format!("cat {}", quote(path)))
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let stdout = child.stdout.take().expect("piped");
        Ok(PhoneReader { child, stdout })
    }
}

/// A file being read from the phone. Dropping it stops the reading.
pub struct PhoneReader {
    child: Child,
    stdout: ChildStdout,
}

impl Read for PhoneReader {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let count = self.stdout.read(buffer)?;
        if count == 0 && !buffer.is_empty() {
            self.finish()?;
        }
        Ok(count)
    }
}

impl PhoneReader {
    fn finish(&mut self) -> io::Result<()> {
        let mut message = String::new();
        if let Some(stderr) = &mut self.child.stderr {
            stderr.read_to_string(&mut message)?;
        }
        if self.child.wait()?.success() {
            Ok(())
        } else {
            Err(io::Error::other(first_line(
                &message,
                "The phone could not read it",
            )))
        }
    }
}

impl Drop for PhoneReader {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The folder as the user knows it.
pub fn describe(folder: &str) -> String {
    match folder.strip_prefix(STORAGE) {
        Some("") => "Internal storage".into(),
        Some(rest) if rest.starts_with('/') => format!("Internal storage{rest}"),
        _ => folder.into(),
    }
}

/// `folder/name`, for paths on the phone.
pub fn join(folder: &str, name: &str) -> String {
    format!("{}/{name}", folder.trim_end_matches('/'))
}

/// The folder that holds `folder`, or nothing at the top of the storage.
pub fn parent(folder: &str) -> Option<String> {
    let (parent, _) = folder.trim_end_matches('/').rsplit_once('/')?;
    Path::new(parent)
        .starts_with(STORAGE)
        .then(|| parent.to_string())
}

/// Puts text in quotes for the phone's shell.
fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// Adds a line such as `1234 1600000000 ./Camera/a.jpg`.
fn add_line(scan: &mut Scan, line: &[u8], on_found: OnFound) {
    let line = String::from_utf8_lossy(line);
    let mut parts = line.splitn(3, ' ');
    let (Some(size), Some(modified), Some(path)) = (parts.next(), parts.next(), parts.next())
    else {
        return;
    };
    let path = path.trim_start_matches("./");
    if line.contains('\u{FFFD}') {
        let reason = "The name contains invalid characters";
        scan.problems.push(Problem::new(path, reason));
        return;
    }
    match (size.parse(), modified.parse()) {
        (Ok(size), Ok(modified)) => {
            let file = FileEntry {
                path: path.into(),
                size,
                modified,
            };
            scan.files.insert(file.path.clone(), file);
        }
        _ => scan.problems.push(Problem::new(path, "Could not be read")),
    }
    let folder = path.rsplit_once('/').map_or("", |(folder, _)| folder);
    on_found(Found {
        folder,
        files: scan.files.len(),
    });
}

/// Turns a message such as `find: ./locked: Permission denied` into a problem.
fn problem(line: &str) -> Problem {
    let line = line.split_once(": ").map_or(line, |(_, rest)| rest);
    match line.rsplit_once(": ") {
        Some((path, reason)) => {
            let path = path.trim_start_matches("./");
            Problem::new(path, format!("Could not be read: {reason}"))
        }
        None => Problem::new("", line),
    }
}

fn first_line(text: &str, otherwise: &str) -> String {
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or(otherwise)
        .into()
}

fn command(program: &Path) -> Command {
    let mut command = Command::new(program);
    platform::without_window(&mut command);
    command
}

/// Picks the phone from the output of `adb devices`.
fn choose_device(devices: &str) -> Result<String, String> {
    let devices: Vec<(&str, &str)> = devices
        .lines()
        .skip(1)
        .filter_map(|line| line.split_once('\t'))
        .collect();
    match devices.as_slice() {
        [] => Err(
            "No phone was found. Connect it by USB, and turn on USB debugging in its \
            Developer options"
                .into(),
        ),
        [(serial, "device")] => Ok(serial.to_string()),
        [(_, "unauthorized")] => Err("Unlock the phone and tap “Allow” to let this computer use \
            USB debugging, then try again"
            .into()),
        [_] => Err(
            "The phone is not responding to USB debugging. Unplug it and connect it \
            again"
                .into(),
        ),
        _ => Err("More than one phone is connected. Connect only the one to back up".into()),
    }
}

fn missing_program() -> String {
    let install = if cfg!(windows) {
        "Install Google's “SDK Platform-Tools” and add their folder to the PATH"
    } else {
        "Install it, for example with “sudo apt install adb”"
    };
    format!("USB debugging needs Android's “adb” program, which was not found. {install}")
}

/// Looks for `adb` where it is usually installed.
fn find_program() -> Option<PathBuf> {
    if let Some(program) = env::var_os(PROGRAM_VARIABLE) {
        return Some(program.into());
    }
    let name = if cfg!(windows) { "adb.exe" } else { "adb" };
    let beside_app = env::current_exe().ok()?.parent().map(Path::to_path_buf);
    let sdk = [
        dirs::data_local_dir().map(|data| data.join("Android/Sdk")),
        dirs::home_dir().map(|home| home.join("Android/Sdk")),
    ];
    let path = env::var_os("PATH").unwrap_or_default();
    let folders = env::split_paths(&path).chain(beside_app).chain(
        sdk.into_iter()
            .flatten()
            .map(|sdk| sdk.join("platform-tools")),
    );
    folders
        .map(|folder| folder.join(name))
        .find(|path| path.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_the_one_phone() {
        let header = "List of devices attached\n";
        assert_eq!(
            choose_device(&format!("{header}abc\tdevice\n")),
            Ok("abc".into())
        );
        for devices in [
            "",
            "abc\tunauthorized\n",
            "abc\toffline\n",
            "abc\tdevice\ndef\tdevice\n",
        ] {
            assert!(choose_device(&format!("{header}{devices}")).is_err());
        }
    }

    #[test]
    fn reads_listed_files() {
        let mut scan = Scan::default();
        let mut folders = Vec::new();
        for line in [
            "3 1600000000 ./Camera/a b.jpg",
            "7 1600000001 ./c.mp4",
            "bad",
        ] {
            add_line(&mut scan, line.as_bytes(), &mut |found| {
                folders.push(found.folder.to_string())
            });
        }
        add_line(&mut scan, b"1 1 ./\xff.jpg", &mut |_| {});
        let file = scan.file("Camera/a b.jpg").unwrap();
        assert_eq!((file.size, file.modified), (3, 1_600_000_000));
        assert_eq!(scan.files.len(), 2);
        assert_eq!(folders, ["Camera", ""]);
        assert_eq!(scan.problems.len(), 1);
        assert_eq!(
            problem("find: ./locked: Permission denied"),
            Problem::new("locked", "Could not be read: Permission denied")
        );
    }

    #[test]
    fn describes_and_moves_between_folders() {
        assert_eq!(describe("/sdcard"), "Internal storage");
        assert_eq!(describe("/sdcard/DCIM"), "Internal storage/DCIM");
        assert_eq!(describe("/sdcardx"), "/sdcardx");
        assert_eq!(join("/sdcard/", "DCIM"), "/sdcard/DCIM");
        assert_eq!(
            parent("/sdcard/DCIM/Camera").as_deref(),
            Some("/sdcard/DCIM")
        );
        assert_eq!(parent("/sdcard/DCIM").as_deref(), Some("/sdcard"));
        assert_eq!(parent("/sdcard"), None);
        assert_eq!(quote("it's"), r"'it'\''s'");
    }
}
