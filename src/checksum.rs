//! Reads files and calculates their checksums.

use std::fs::File;
use std::io::{self, Read};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use sha2::{Digest, Sha256};

use crate::failure::{Failure, Stopped};

const CHUNK: usize = 1 << 20;

/// Called with the number of bytes just read, to show progress.
pub type OnRead<'a> = &'a mut dyn FnMut(u64);

/// Checksum of the file at `path`, which must be `size` bytes long.
pub fn of_file(
    path: &Path,
    size: u64,
    cancel: &AtomicBool,
    on_read: OnRead,
) -> Result<String, Failure> {
    of_stream(File::open(path)?, size, cancel, |chunk| {
        on_read(chunk.len() as u64);
        Ok(())
    })
}

/// Checksum of everything in `source`, passing each chunk to `each_chunk`.
pub fn of_stream(
    source: impl Read,
    size: u64,
    cancel: &AtomicBool,
    mut each_chunk: impl FnMut(&[u8]) -> io::Result<()>,
) -> Result<String, Failure> {
    let mut hasher = Sha256::new();
    let mut total = 0;
    read_chunks(source, cancel, |chunk| {
        hasher.update(chunk);
        total += chunk.len() as u64;
        each_chunk(chunk)
    })?;
    if total != size {
        return Err(Failure::File(
            "The file changed, or could not be read completely".into(),
        ));
    }
    Ok(hex(&hasher.finalize()))
}

fn read_chunks(
    mut source: impl Read,
    cancel: &AtomicBool,
    mut each_chunk: impl FnMut(&[u8]) -> io::Result<()>,
) -> Result<(), Failure> {
    let mut buffer = vec![0; CHUNK];
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(Stopped::cancelled().into());
        }
        match source.read(&mut buffer) {
            Ok(0) => return Ok(()),
            Ok(length) => each_chunk(&buffer[..length])?,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error.into()),
        }
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}
