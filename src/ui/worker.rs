//! Runs the slow work away from the window, and decides which screen is next.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use dioxus::prelude::*;
use futures_util::StreamExt;
use photos_backup_tool::backup::Report;
use photos_backup_tool::job::{Job, Preview};
use photos_backup_tool::progress::Progress;
use tokio::sync::watch;
use tokio::task::spawn_blocking;

/// Faster updates would not be visible.
const UPDATE_INTERVAL: Duration = Duration::from_millis(50);

pub enum Screen {
    Setup {
        error: Option<String>,
    },
    Scanning,
    Preview {
        job: Arc<Job>,
        preview: Preview,
    },
    Running {
        progress: Option<Progress>,
        cancel: CancelFlag,
    },
    Summary {
        report: Report,
        ignored: Vec<String>,
    },
}

impl Screen {
    pub fn start() -> Self {
        Self::Setup { error: None }
    }

    fn failed(error: impl ToString) -> Self {
        Self::Setup {
            error: Some(error.to_string()),
        }
    }
}

#[derive(Clone, Default)]
pub struct CancelFlag(Arc<AtomicBool>);

impl CancelFlag {
    pub fn set(&self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

pub enum Command {
    Prepare {
        phone_folder: PathBuf,
        backup_folder: PathBuf,
    },
    Run(Arc<Job>),
}

/// Starts a worker that carries out commands one at a time.
pub fn use_worker(screen: Signal<Screen>) -> Coroutine<Command> {
    use_coroutine(move |mut commands: UnboundedReceiver<Command>| {
        let mut screen = screen;
        async move {
            while let Some(command) = commands.next().await {
                let next = match command {
                    Command::Prepare {
                        phone_folder,
                        backup_folder,
                    } => {
                        screen.set(Screen::Scanning);
                        prepare(phone_folder, backup_folder).await
                    }
                    Command::Run(job) => run(job, screen).await,
                };
                discard_waiting(&mut commands);
                screen.set(next);
            }
        }
    })
}

/// Anything sent while busy, such as by a double click, was meant for a screen
/// that is no longer shown.
fn discard_waiting(commands: &mut UnboundedReceiver<Command>) {
    while commands.try_recv().is_ok() {}
}

async fn prepare(phone_folder: PathBuf, backup_folder: PathBuf) -> Screen {
    let work = move || {
        let job = Job::prepare(&phone_folder, &backup_folder)?;
        let preview = job.preview();
        Ok::<_, String>((Arc::new(job), preview))
    };
    match spawn_blocking(work).await {
        Ok(Ok((job, preview))) => Screen::Preview { job, preview },
        Ok(Err(error)) => Screen::failed(error),
        Err(error) => Screen::failed(error),
    }
}

async fn run(job: Arc<Job>, mut screen: Signal<Screen>) -> Screen {
    let cancel = CancelFlag::default();
    screen.set(Screen::Running {
        progress: None,
        cancel: cancel.clone(),
    });
    let ignored = job.preview().ignored;
    let (sender, updates) = watch::channel(None);
    let work = spawn_blocking(move || {
        job.run(&cancel.0, &mut |progress| {
            sender.send_replace(Some(progress));
        })
    });
    show_progress(updates, screen).await;
    match work.await {
        Ok(Ok(report)) => Screen::Summary { report, ignored },
        Ok(Err(error)) => Screen::failed(format!("The backup could not start: {error}")),
        Err(error) => Screen::failed(error),
    }
}

/// Keeps the screen up to date until the work ends, skipping updates that come
/// too quickly.
async fn show_progress(mut updates: watch::Receiver<Option<Progress>>, mut screen: Signal<Screen>) {
    while updates.changed().await.is_ok() {
        let latest = updates.borrow_and_update().clone();
        if let Screen::Running { progress, .. } = &mut *screen.write() {
            *progress = latest;
        }
        tokio::time::sleep(UPDATE_INTERVAL).await;
    }
}
