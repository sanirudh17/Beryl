// SPDX-License-Identifier: AGPL-3.0-only
//! The design system as the views see it (BUILD §11 System, step 10; D-156): tokens, screens and
//! themes copied between projects. Every change sends `design-changed`, from the user's commands,
//! from agents' MCP tools and from peers in a room.

use crate::collab::Cm;
use crate::documents::Workspace;
use beryl_core::design::{Screen, Theme, Token};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::sync::Arc;
use tauri::{AppHandle, Emitter};

type Ws<'a> = tauri::State<'a, Arc<Workspace>>;

/// The person at this machine.
const USER: &str = "user:local";

/// The project maps the design views follow.
pub const MAPS: &[&str] = &["tokens", "screens", "components", "tastes", "guidelines", "decisions", "brief", "pins", "rules", "libraries"];

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct DesignChanged {
    pub project: String,
    /// Which part changed: a project map name (`tokens`, `components`, `brief`…).
    pub what: String,
}

pub fn changed(app: &AppHandle, project: &str, what: &str) {
    let _ = app.emit("design-changed", DesignChanged { project: project.to_owned(), what: what.to_owned() });
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DesignSystem {
    pub tokens: Vec<Token>,
    pub screens: Vec<Screen>,
    /// The custom properties every frame gets.
    pub css: String,
}

#[tauri::command]
#[specta::specta]
pub fn design_system(ws: Ws<'_>, project: String) -> Result<DesignSystem, String> {
    ws.with(&project, |p| Ok(DesignSystem { tokens: p.tokens(), screens: p.screens(), css: p.tokens_css() }))
}

/// Adds or edits a token (`was` names it before a rename).
#[tauri::command]
#[specta::specta]
pub fn token_put(app: AppHandle, ws: Ws<'_>, cm: Cm<'_>, project: String, token: Token, was: Option<String>) -> Result<Token, String> {
    cm.ensure_can_edit_nodes(&project)?;
    let t = ws.with(&project, |p| p.put_token(token, was.as_deref(), USER))?;
    changed(&app, &project, "tokens");
    Ok(t)
}

#[tauri::command]
#[specta::specta]
pub fn token_remove(app: AppHandle, ws: Ws<'_>, cm: Cm<'_>, project: String, name: String) -> Result<(), String> {
    cm.ensure_can_edit_nodes(&project)?;
    ws.with(&project, |p| p.remove_token(&name, USER))?;
    changed(&app, &project, "tokens");
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn screens_set(app: AppHandle, ws: Ws<'_>, cm: Cm<'_>, project: String, screens: Vec<Screen>) -> Result<Vec<Screen>, String> {
    cm.ensure_can_edit_nodes(&project)?;
    let s = ws.with(&project, |p| p.set_screens(screens, USER))?;
    changed(&app, &project, "screens");
    Ok(s)
}

/// The project's theme as text for the clipboard.
#[tauri::command]
#[specta::specta]
pub fn theme_copy(ws: Ws<'_>, project: String) -> Result<String, String> {
    let t = ws.with(&project, |p| Ok(p.theme()))?;
    serde_json::to_string_pretty(&t).map_err(|e| e.to_string())
}

/// Pastes a copied theme: merge keeps tokens the theme lacks, replace removes them. Returns the
/// names a replace removed.
#[tauri::command]
#[specta::specta]
pub fn theme_paste(app: AppHandle, ws: Ws<'_>, cm: Cm<'_>, project: String, text: String, replace: bool) -> Result<Vec<String>, String> {
    cm.ensure_can_edit_nodes(&project)?;
    let theme = Theme::parse(&text)?;
    let removed = ws.with(&project, |p| p.apply_theme(&theme, replace, USER))?;
    changed(&app, &project, "tokens");
    changed(&app, &project, "screens");
    Ok(removed)
}
