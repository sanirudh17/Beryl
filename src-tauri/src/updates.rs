// SPDX-License-Identifier: AGPL-3.0-only
//! Updates (BUILD §14 step 15): the Tauri updater, run from Rust only, so the webview gets no
//! updater permission. A release publishes `latest.json` and the signed installer on GitHub
//! Releases; the app checks it after launch, every two hours and when the window comes back, for the
//! update card (UpdatePopup.tsx, D-240), and when the user asks in Settings › About.

use serde::Serialize;
use specta::Type;
use tauri::AppHandle;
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

/// Asks the release feed whether a newer Beryl is out.
#[tauri::command]
#[specta::specta]
pub async fn update_check(app: AppHandle) -> Result<UpdateInfo, String> {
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
