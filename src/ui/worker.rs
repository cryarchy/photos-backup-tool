//! Runs the slow work away from the window, and decides which screen is next.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use dioxus::prelude::*;
use futures_util::StreamExt;
use photos_backup_tool::backup::Report;
use photos_backup_tool::job::{Job, Preview};
use photos_backup_tool::phone::PhoneFolder;
use photos_backup_tool::progress::{Progress, Search};
use tokio::sync::watch;
use tokio::task::{JoinError, spawn_blocking};

/// Faster updates would not be visible.
const UPDATE_INTERVAL: Duration = Duration::from_millis(50);

pub enum Screen {
    Setup {
        error: Option<String>,
    },
    Scanning {
        /// Missing until the folders have been opened.
        search: Option<Search>,
        cancel: CancelFlag,
    },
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
        /// Whether to remind the user to turn USB debugging off.
        usb_debugging: bool,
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

    fn is_set(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

pub enum Command {
    Prepare {
        phone_folder: PhoneFolder,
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
                    } => prepare(phone_folder, backup_folder, screen).await,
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

async fn prepare(
    phone_folder: PhoneFolder,
    backup_folder: PathBuf,
    mut screen: Signal<Screen>,
) -> Screen {
    let cancel = CancelFlag::default();
    screen.set(Screen::Scanning {
        search: None,
        cancel: cancel.clone(),
    });
    let flag = cancel.clone();
    let work = move |updates: Updates<Search>| {
        let on_search = |search| updates.show(search);
        let job = Job::prepare(phone_folder, &backup_folder, &flag.0, on_search)?;
        let preview = job.preview();
        Ok::<_, String>((Arc::new(job), preview))
    };
    let show = |latest| {
        if let Screen::Scanning { search, .. } = &mut *screen.write() {
            *search = Some(latest);
        }
    };
    match in_background(work, show).await {
        _ if cancel.is_set() => Screen::start(),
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
    let usb_debugging = job.uses_usb_debugging();
    let work = move |updates: Updates<Progress>| {
        job.run(&cancel.0, &mut |progress| updates.show(progress))
    };
    let show = |latest| {
        if let Screen::Running { progress, .. } = &mut *screen.write() {
            *progress = Some(latest);
        }
    };
    match in_background(work, show).await {
        Ok(Ok(report)) => Screen::Summary {
            report,
            ignored,
            usb_debugging,
        },
        Ok(Err(error)) => Screen::failed(format!("The backup could not start: {error}")),
        Err(error) => Screen::failed(error),
    }
}

/// Lets background work say how far it has got.
struct Updates<P>(watch::Sender<Option<P>>);

impl<P> Updates<P> {
    fn show(&self, update: P) {
        self.0.send_replace(Some(update));
    }
}

/// Runs `work` away from the window. Passes its updates to `show` until it ends,
/// skipping any that come too quickly.
async fn in_background<P: Clone + Send + Sync + 'static, T: Send + 'static>(
    work: impl FnOnce(Updates<P>) -> T + Send + 'static,
    mut show: impl FnMut(P),
) -> Result<T, JoinError> {
    let (sender, mut updates) = watch::channel(None);
    let work = spawn_blocking(move || work(Updates(sender)));
    while updates.changed().await.is_ok() {
        let latest = updates.borrow_and_update().clone();
        latest.into_iter().for_each(&mut show);
        tokio::time::sleep(UPDATE_INTERVAL).await;
    }
    work.await
}
