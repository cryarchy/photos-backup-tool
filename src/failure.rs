//! Tells problems with one file apart from those that end the backup.

use std::io;

#[derive(Debug)]
pub enum Failure {
    /// Only this file is affected.
    File(String),
    /// Nothing more can be done.
    Stop(Stopped),
}

/// Why the backup ended early.
#[derive(Debug)]
pub struct Stopped(pub String);

impl Stopped {
    pub fn cancelled() -> Self {
        Self("The backup was cancelled".into())
    }
}

impl From<Stopped> for Failure {
    fn from(stopped: Stopped) -> Self {
        Failure::Stop(stopped)
    }
}

impl From<io::Error> for Failure {
    fn from(error: io::Error) -> Self {
        if error.kind() == io::ErrorKind::StorageFull {
            Failure::Stop(Stopped("The drive is full".into()))
        } else {
            Failure::File(error.to_string())
        }
    }
}
