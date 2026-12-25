// SPDX-License-Identifier: AGPL-3.0-only
//! Updates (BUILD §14 step 15): the Tauri updater, run from Rust only, so the webview gets no
//! updater permission. A release publishes `latest.json` and the signed installer on GitHub
//! Releases; the app checks it as it starts, every two hours and when the window comes back, for the
//! update card (UpdatePopup.tsx, D-240, D-259), and when the user asks in Settings › About.

use serde::Serialize;
use specta::Type;
use tauri::async_runtime::{JoinHandle, Mutex};
use tauri::{AppHandle, Manager};
use tauri_plugin_updater::UpdaterExt;

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    /// The running version.
    pub current: String,
    /// The newer version, when there is one.
    pub available: Option<String>,
    /// Its release notes.
    pub notes: Option<String>,
}

/// The check that starts with Beryl, until the window asks for its answer. Asked before the window
/// loads, it is usually back before a large project keeps the main thread busy (D-259).
pub struct Early(Mutex<Option<JoinHandle<Result<UpdateInfo, String>>>>);

pub fn check_early(app: &AppHandle) {
    app.manage(Early(Mutex::new(Some(tauri::async_runtime::spawn(look(app.clone()))))));
}

/// Asks the release feed whether a newer Beryl is out. The first call gets the answer to the check
/// that started with Beryl, unless that one failed.
#[tauri::command]
#[specta::specta]
pub async fn update_check(app: AppHandle) -> Result<UpdateInfo, String> {
    let early = match app.try_state::<Early>() {
        Some(e) => e.0.lock().await.take(),
        None => None,
    };
    if let Some(job) = early
        && let Ok(Ok(info)) = job.await
    {
        return Ok(info);
    }
    look(app).await
}

async fn look(app: AppHandle) -> Result<UpdateInfo, String> {
    let current = app.package_info().version.to_string();
    let updater = app.updater().map_err(|e| e.to_string())?;
    let update = updater.check().await.map_err(|e| {
        tracing::warn!("update check failed: {e}");
        "Couldn't check for updates. Beryl looks for them on GitHub Releases; check your connection and try again.".to_string()
    })?;
    Ok(UpdateInfo { current, available: update.as_ref().map(|u| u.version.clone()), notes: update.and_then(|u| u.body) })
}

/// Downloads the newer Beryl, checks its signature and runs its installer (which closes Beryl).
#[tauri::command]
#[specta::specta]
pub async fn update_install(app: AppHandle) -> Result<(), String> {
    let updater = app.updater().map_err(|e| e.to_string())?;
    let update = updater.check().await.map_err(|e| e.to_string())?.ok_or("Beryl is up to date")?;
    update.download_and_install(|_, _| {}, || {}).await.map_err(|e| {
        tracing::warn!("update install failed: {e}");
        "The update didn't install, and nothing was changed. Try again, or download it from GitHub Releases.".to_string()
    })?;
    app.restart()
}
