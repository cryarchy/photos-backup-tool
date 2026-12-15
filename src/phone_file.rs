//! Reads a file from the phone without waiting forever if it stops answering.

use std::io::{self, Read};
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::thread;
use std::time::Duration;

use crate::patience::receive;

const CHUNK: usize = 1 << 20;
/// How many chunks may wait to be written, so that a slow drive does not let a
/// large video fill the memory.
const CHUNKS_AHEAD: usize = 4;
/// The first file can take a while, because the system may first list its folder.
const LIMIT: Duration = Duration::from_secs(3 * 60);

type Chunk = io::Result<Vec<u8>>;

pub struct PhoneFile<'a> {
    chunks: Receiver<Chunk>,
    current: io::Cursor<Vec<u8>>,
    cancel: &'a AtomicBool,
}

impl<'a> PhoneFile<'a> {
    /// Reads what `open` gives. If it fails, the error comes with the first read.
    pub fn open<R: Read>(
        open: impl FnOnce() -> io::Result<R> + Send + 'static,
        cancel: &'a AtomicBool,
    ) -> Self {
        let (sender, chunks) = sync_channel(CHUNKS_AHEAD);
        thread::spawn(move || send_chunks(open, &sender));
        Self {
            chunks,
            current: io::Cursor::default(),
            cancel,
        }
    }
}

impl Read for PhoneFile<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let count = self.current.read(buffer)?;
        if count > 0 || buffer.is_empty() {
            return Ok(count);
        }
        match receive(&self.chunks, LIMIT, self.cancel)? {
            Some(chunk) => {
                self.current = io::Cursor::new(chunk?);
                self.current.read(buffer)
            }
            None => Ok(0),
        }
    }
}

/// Ends early if the reader is gone.
fn send_chunks<R: Read>(open: impl FnOnce() -> io::Result<R>, chunks: &SyncSender<Chunk>) {
    let mut file = match open() {
        Ok(file) => file,
        Err(error) => {
            let _ = chunks.send(Err(error));
            return;
        }
    };
    loop {
        let chunk = read_chunk(&mut file);
        let more = chunk.as_ref().is_ok_and(|data| !data.is_empty());
        if chunks.send(chunk).is_err() || !more {
            return;
        }
    }
}

/// Returns an empty chunk at the end of the file.
fn read_chunk(file: &mut impl Read) -> Chunk {
    let mut data = Vec::with_capacity(CHUNK);
    file.take(CHUNK as u64).read_to_end(&mut data)?;
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_whole_files() {
        let dir = tempfile::tempdir().unwrap();
        for size in [0, 1, CHUNK, CHUNK * 2 + 5] {
            let path = dir.path().join("file");
            let contents: Vec<u8> = (0..size).map(|i| (i % 251) as u8).collect();
            std::fs::write(&path, &contents).unwrap();
            let mut found = Vec::new();
            PhoneFile::open(move || std::fs::File::open(path), &AtomicBool::new(false))
                .read_to_end(&mut found)
                .unwrap();
            assert!(found == contents, "{size}");
        }
    }

    #[test]
    fn reports_a_missing_file() {
        let cancel = AtomicBool::new(false);
        let mut file = PhoneFile::open(|| std::fs::File::open("/not/here"), &cancel);
        let error = file.read(&mut [0; 10]).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_file_that_never_answers_can_be_cancelled() {
        use std::sync::atomic::Ordering;
        // Opening a pipe that nobody writes to waits forever, like a stuck phone.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("pipe");
        rustix::fs::mknodat(
            rustix::fs::CWD,
            &path,
            rustix::fs::FileType::Fifo,
            rustix::fs::Mode::RUSR,
            0,
        )
        .unwrap();
        let cancel = AtomicBool::new(false);
        thread::scope(|scope| {
            scope.spawn(|| {
                thread::sleep(Duration::from_millis(50));
                cancel.store(true, Ordering::Relaxed);
            });
            let error = PhoneFile::open(move || std::fs::File::open(path), &cancel)
                .read(&mut [0; 10])
                .unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::Interrupted);
        });
    }
}
