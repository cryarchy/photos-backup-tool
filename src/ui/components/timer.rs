use std::time::{Duration, Instant};

use dioxus::prelude::*;
use photos_backup_tool::format;

/// Shows how long it has been on the screen.
#[component]
pub fn Elapsed() -> Element {
    let seconds = use_seconds_since(());
    let time = format::duration(seconds);
    rsx! {
        span { "{time}" }
    }
}

/// Shows its contents only once `activity` has not changed for `after` seconds.
#[component]
pub fn WhenQuiet(activity: String, after: u64, children: Element) -> Element {
    let seconds = use_seconds_since(activity);
    rsx! {
        if seconds >= after {
            {children}
        }
    }
}

/// Whole seconds since `value` last changed.
fn use_seconds_since<T: PartialEq + Clone + 'static>(value: T) -> u64 {
    let mut seconds = use_signal(|| 0);
    let mut since = use_signal(Instant::now);
    use_effect(use_reactive!(|value| {
        let _ = value;
        since.set(Instant::now());
        seconds.set(0);
    }));
    use_future(move || async move {
        loop {
            tokio::time::sleep(Duration::from_secs(1)).await;
            let elapsed = since.peek().elapsed().as_secs();
            seconds.set(elapsed);
        }
    });
    seconds()
}
