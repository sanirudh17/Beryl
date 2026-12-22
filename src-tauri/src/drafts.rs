// SPDX-License-Identifier: AGPL-3.0-only
//! The user's side of drafts (D-247): list them, compare one with its page, apply or discard it.

use crate::collab::Cm;
use crate::documents::Workspace;
use beryl_core::drafts::{Applied, Comparison, Draft};
use std::sync::Arc;
use tauri::AppHandle;

type Ws<'a> = tauri::State<'a, Arc<Workspace>>;

const USER: &str = "user:local";

fn changed(app: &AppHandle, project: &str) {
    for what in ["drafts", "components", "comments"] {
        crate::design::changed(app, project, what);
    }
}

#[tauri::command]
#[specta::specta]
pub fn draft_list(ws: Ws<'_>, project: String) -> Result<Vec<Draft>, String> {
    ws.with(&project, |p| Ok(p.drafts()))
}

#[tauri::command]
#[specta::specta]
pub fn draft_compare(ws: Ws<'_>, project: String, id: String) -> Result<Comparison, String> {
    ws.with(&project, |p| p.compare_draft(&id))
}

/// Merges a draft into its page. Every conflict is in `take_draft` or `keep_page`.
#[tauri::command]
#[specta::specta]
pub fn draft_apply(app: AppHandle, ws: Ws<'_>, cm: Cm<'_>, project: String, id: String, take_draft: Vec<String>, keep_page: Vec<String>) -> Result<Applied, String> {
    cm.ensure_can_edit_nodes(&project)?;
    let r = ws.with(&project, |p| p.apply_draft(&id, &take_draft, &keep_page, USER))?;
    changed(&app, &project);
    Ok(r)
}

#[tauri::command]
#[specta::specta]
pub fn draft_discard(app: AppHandle, ws: Ws<'_>, cm: Cm<'_>, project: String, id: String) -> Result<Draft, String> {
    cm.ensure_can_edit_nodes(&project)?;
    let d = ws.with(&project, |p| p.discard_draft(&id, USER))?;
    changed(&app, &project);
    Ok(d)
}
