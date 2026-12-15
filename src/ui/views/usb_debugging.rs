//! Asks a phone connected with USB debugging, without freezing the window.

use std::time::Duration;

use photos_backup_tool::adb::Adb;

/// A phone with thousands of files in a folder can take a while to list it.
const LIMIT: Duration = Duration::from_secs(60);

/// Connects to the phone and does `work`. The error is worded for the user.
pub async fn ask_phone<T: Send + 'static>(
    work: impl FnOnce(Adb) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let task = tokio::task::spawn_blocking(move || work(Adb::connect()?));
    match tokio::time::timeout(LIMIT, task).await {
        Ok(Ok(result)) => result,
        Ok(Err(error)) => Err(error.to_string()),
        Err(_) => Err("The phone did not answer. Unplug it and connect it again".into()),
    }
}

/// Checks that the phone answers, and returns its name.
pub async fn test_connection() -> Result<String, String> {
    ask_phone(|adb| {
        adb.model()
            .map_err(|error| format!("The phone did not answer: {error}"))
    })
    .await
}
