//! Tells problems with one file apart from those that end the backup.

use std::io;

use crate::patience::GaveUp;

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

    pub fn no_answer(device: &str) -> Self {
        Self(format!(
            "The {device} stopped responding. Unplug it and connect it again"
        ))
    }

    /// Why waiting for `device` ended.
    pub fn waiting_for(device: &str, reason: GaveUp) -> Self {
        match reason {
            GaveUp::Cancelled => Self::cancelled(),
            GaveUp::NoAnswer => Self::no_answer(device),
        }
    }
}

impl From<Stopped> for Failure {
    fn from(stopped: Stopped) -> Self {
        Failure::Stop(stopped)
    }
}

impl From<io::Error> for Failure {
    fn from(error: io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::StorageFull => Stopped("The drive is full".into()).into(),
            io::ErrorKind::TimedOut => Stopped::no_answer("phone").into(),
            _ => Failure::File(error.to_string()),
        }
    }
}
