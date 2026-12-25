// SPDX-License-Identifier: AGPL-3.0-only
//! Commands for edits that reach past one layer: find and replace (D-262), versions of one
//! element (D-263), and scaling (D-264).

use std::sync::Arc;

use beryl_core::ops::Op;
use beryl_core::replace::{Found, Pick, Query};
use beryl_core::versions::Version;
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{AppHandle, Manager};

use crate::documents::{LOCAL_USER, Workspace};

async fn off<T: Send + 'static>(app: AppHandle, f: impl FnOnce(&Workspace) -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(move || f(&app.state::<Arc<Workspace>>())).await.map_err(|e| e.to_string())?
}

/// What a replace did.
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Replaced {
    pub total: u32,
    /// Locked layers with a match, left as they are.
    pub locked: u32,
}

#[tauri::command]
#[specta::specta]
pub async fn find_text(app: AppHandle, project: String, query: Query, put: Option<String>) -> Result<Found, String> {
    off(app, move |ws| ws.with(&project, |p| p.find_text(&query, put.as_deref()))?).await
}

#[tauri::command]
#[specta::specta]
pub async fn replace_text(app: AppHandle, project: String, query: Query, put: String, picks: Option<Vec<Pick>>) -> Result<Replaced, String> {
    app.state::<Arc<crate::collab::CollabManager>>().ensure_can_edit_nodes(&project)?;
    let (found, left) = off(app, move |ws| ws.with(&project, |p| p.replace_text(&query, &put, picks.as_deref(), LOCAL_USER))?).await?;
    Ok(Replaced { total: found.total, locked: left.len() as u32 })
}

#[tauri::command]
#[specta::specta]
pub async fn version_list(app: AppHandle, project: String, page: String, id: String) -> Result<Vec<Version>, String> {
    off(app, move |ws| ws.with(&project, |p| p.versions(&page, &id))).await
}

#[tauri::command]
#[specta::specta]
pub async fn version_add(app: AppHandle, project: String, page: String, id: String) -> Result<Vec<Version>, String> {
    app.state::<Arc<crate::collab::CollabManager>>().ensure_can_edit_nodes(&project)?;
    off(app, move |ws| ws.with(&project, |p| p.add_versions(&page, &id, &[(None, None)], LOCAL_USER))).await
}

/// Shows a version, or with `keep` makes it the only one.
#[tauri::command]
#[specta::specta]
pub async fn version_show(app: AppHandle, project: String, page: String, id: String, keep: bool) -> Result<(), String> {
    app.state::<Arc<crate::collab::CollabManager>>().ensure_can_edit_nodes(&project)?;
    off(app, move |ws| ws.with(&project, |p| if keep { p.keep_version(&page, &id, LOCAL_USER) } else { p.show_version(&page, &id, LOCAL_USER) })).await
}

/// Scales layers or frames with everything in them. `at` places frames, `extra` is written in the
/// same step.
#[tauri::command]
#[specta::specta]
#[allow(clippy::too_many_arguments)]
pub async fn scale_layers(app: AppHandle, project: String, page: String, ids: Vec<String>, by: f64, at: Vec<(String, f64, f64)>, extra: Vec<Op>) -> Result<u32, String> {
    app.state::<Arc<crate::collab::CollabManager>>().ensure_can_edit_nodes(&project)?;
    off(app, move |ws| ws.with(&project, |p| p.scale(&page, &ids, by, &at, &extra, LOCAL_USER))).await
}
