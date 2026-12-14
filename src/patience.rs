//! Keeps the app responsive when a device stops answering.
//!
//! A request to a phone that has stopped answering can wait forever, and nothing
//! can interrupt it. So such work is done on a helper thread, and the caller
//! gives up on that thread if it shows no sign of life, or if the user cancels.
//! An abandoned thread ends by itself once the device is unplugged.

use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread;
use std::time::{Duration, Instant};

/// How quickly a cancellation is noticed.
const CHECK_INTERVAL: Duration = Duration::from_millis(100);

#[derive(Debug, PartialEq, Eq)]
pub enum GaveUp {
    Cancelled,
    NoAnswer,
}

/// Waits for the next message, for at most `limit`. Returns nothing if the
/// sender has finished.
pub fn receive<T>(
    messages: &Receiver<T>,
    limit: Duration,
    cancel: &AtomicBool,
) -> Result<Option<T>, GaveUp> {
    let start = Instant::now();
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(GaveUp::Cancelled);
        }
        match messages.recv_timeout(CHECK_INTERVAL.min(limit)) {
            Ok(message) => return Ok(Some(message)),
            Err(RecvTimeoutError::Disconnected) => return Ok(None),
            Err(RecvTimeoutError::Timeout) if start.elapsed() >= limit => {
                return Err(GaveUp::NoAnswer);
            }
            Err(RecvTimeoutError::Timeout) => {}
        }
    }
}

enum Message<S, T> {
    Sign(S),
    Done(T),
}

/// Lets `work` show that it is still getting somewhere.
pub struct SignOfLife<S, T>(Sender<Message<S, T>>);

impl<S, T> SignOfLife<S, T> {
    /// Returns false if nobody is waiting any more, so that the work can stop.
    pub fn show(&self, sign: S) -> bool {
        self.0.send(Message::Sign(sign)).is_ok()
    }
}

/// Runs `work` on a helper thread, passing on each sign of life. Gives up if
/// there is none for as long as `limit`.
pub fn supervise<S: Send + 'static, T: Send + 'static>(
    limit: Duration,
    cancel: &AtomicBool,
    mut on_sign: impl FnMut(S),
    work: impl FnOnce(&SignOfLife<S, T>) -> T + Send + 'static,
) -> Result<T, GaveUp> {
    let (sender, messages) = channel();
    thread::spawn(move || {
        let life = SignOfLife(sender);
        let result = work(&life);
        let _ = life.0.send(Message::Done(result));
    });
    loop {
        match receive(&messages, limit, cancel)? {
            Some(Message::Sign(sign)) => on_sign(sign),
            Some(Message::Done(result)) => return Ok(result),
            // The helper thread crashed.
            None => return Err(GaveUp::NoAnswer),
        }
    }
}

impl From<GaveUp> for io::Error {
    fn from(reason: GaveUp) -> Self {
        match reason {
            GaveUp::Cancelled => io::ErrorKind::Interrupted.into(),
            GaveUp::NoAnswer => io::ErrorKind::TimedOut.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHORT: Duration = Duration::from_millis(50);
    const LONG: Duration = Duration::from_secs(60);

    fn never_answers<S, T>(_: &SignOfLife<S, T>) -> T {
        loop {
            thread::park();
        }
    }

    #[test]
    fn returns_the_result_and_the_signs() {
        let mut signs = Vec::new();
        let work = |life: &SignOfLife<i32, &str>| {
            life.show(1);
            life.show(2);
            "done"
        };
        let result = supervise(LONG, &AtomicBool::new(false), |s| signs.push(s), work);
        assert_eq!(result, Ok("done"));
        assert_eq!(signs, [1, 2]);
    }

    #[test]
    fn slow_work_is_fine_while_it_shows_signs_of_life() {
        let work = |life: &SignOfLife<(), ()>| {
            for _ in 0..10 {
                thread::sleep(Duration::from_millis(30));
                life.show(());
            }
        };
        let limit = Duration::from_millis(200);
        assert_eq!(
            supervise(limit, &AtomicBool::new(false), |_| {}, work),
            Ok(())
        );
    }

    #[test]
    fn gives_up_without_an_answer() {
        let result = supervise(
            SHORT,
            &AtomicBool::new(false),
            |_: ()| {},
            never_answers::<_, ()>,
        );
        assert_eq!(result, Err(GaveUp::NoAnswer));
    }

    #[test]
    fn gives_up_when_cancelled_during_a_wait() {
        let cancel = AtomicBool::new(false);
        let start = Instant::now();
        thread::scope(|scope| {
            scope.spawn(|| {
                thread::sleep(SHORT);
                cancel.store(true, Ordering::Relaxed);
            });
            let result = supervise(LONG, &cancel, |_: ()| {}, never_answers::<_, ()>);
            assert_eq!(result, Err(GaveUp::Cancelled));
        });
        assert!(start.elapsed() < Duration::from_secs(5));
    }
}
