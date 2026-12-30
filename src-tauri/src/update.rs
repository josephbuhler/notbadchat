//! Finds a new version on GitHub, downloads it, and installs it when the person asks. The download
//! must carry a signature from the project owner's key, or it is thrown away.
use crate::Core;
use serde_json::{Value, json};
use std::{sync::Mutex, time::Duration};
use tauri::{
    AppHandle, Emitter, Manager,
    async_runtime::{block_on, spawn_blocking},
};
use tauri_plugin_updater::{Update, UpdaterExt};

const EVERY: Duration = Duration::from_secs(6 * 60 * 60);

/// A checked download that waits for the person to press "Restart to update".
#[derive(Default)]
pub struct Ready(Mutex<Option<(Update, Vec<u8>)>>);

impl Ready {
    fn version(&self) -> Option<String> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|(u, _)| u.version.clone())
    }
}

/// Looks when the app opens, and then a few times a day. No internet or no new version is not worth a message.
pub async fn watch(app: AppHandle) {
    // A build without a public key cannot check a download, so it does not look for one.
    if app.config().plugins.0.get("updater").and_then(|c| c["pubkey"].as_str()).unwrap_or("").is_empty() {
        return;
    }
    loop {
        let _ = look(&app).await;
        tokio::time::sleep(EVERY).await;
    }
}

async fn look(app: &AppHandle) -> tauri_plugin_updater::Result<()> {
    let handle = app.clone();
    let updater = app.updater_builder().on_before_exit(move || leave(&handle)).build()?;
    let Some(update) = updater.check().await? else { return Ok(()) };
    let ready = app.state::<Ready>();
    if ready.version().as_ref() == Some(&update.version) {
        return Ok(());
    }
    let bytes = update.download(|_, _| {}, || {}).await?;
    *ready.0.lock().unwrap_or_else(|e| e.into_inner()) = Some((update, bytes));
    let _ = app.emit("notbadchat", json!({"type": "update"}));
    Ok(())
}

/// Closes the history and tells friends we left. Never hangs on the way out.
pub fn leave(app: &AppHandle) {
    if let Ok(node) = &app.state::<Core>().0 {
        let _ = block_on(async { tokio::time::timeout(Duration::from_secs(2), node.close()).await });
    }
}

#[tauri::command]
pub fn update_info(app: AppHandle) -> Value {
    json!({"version": app.package_info().version.to_string(), "ready": app.state::<Ready>().version()})
}

/// The button in Settings. Says whether a new version is waiting.
#[tauri::command]
pub async fn update_check(app: AppHandle) -> Result<bool, String> {
    look(&app).await.map_err(|_| "NotBadChat could not check for a new version. Check your internet, then try again")?;
    Ok(app.state::<Ready>().version().is_some())
}

/// On Windows the installer takes over and opens the new version. On a Mac the app is swapped, then opened again.
#[tauri::command]
pub async fn update_install(app: AppHandle) -> Result<(), String> {
    let handle = app.clone();
    let done = spawn_blocking(move || {
        let ready = handle.state::<Ready>();
        let held = ready.0.lock().unwrap_or_else(|e| e.into_inner());
        held.as_ref().map(|(u, bytes)| u.install(bytes))
    });
    match done.await {
        Ok(Some(Ok(()))) => app.restart(),
        Ok(None) => Ok(()),
        _ => Err("The update could not be installed. Download it from the NotBadChat page on GitHub".into()),
    }
}
