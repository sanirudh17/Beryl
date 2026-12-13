// SPDX-License-Identifier: AGPL-3.0-only
//! The task board and claims as the views see them (BUILD §9): commands for the board, and the
//! `board-changed` event every change sends, from the user's commands and from agents' MCP tools.

use crate::documents::Workspace;
use beryl_core::model::FrameBox;
use beryl_core::project::{Claim, Project};
use beryl_core::tasks::{self, Task, TaskStatus};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::sync::Arc;
use tauri::{AppHandle, Emitter};

type Ws<'a> = tauri::State<'a, Arc<Workspace>>;
use crate::collab::Cm;

/// The person at this machine; agents write as `agent:<client>`.
const USER: &str = "user:local";

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct BoardChanged {
    pub project: String,
}

/// Tells every view that a project's tasks or claims moved.
pub fn changed(app: &AppHandle, project: &str) {
    let _ = app.emit("board-changed", BoardChanged { project: project.to_owned() });
}

/// Where a task's result will land: right of every frame and every other card's ghost on the page.
pub fn place(p: &mut Project, page: &str, own: &str, w: f64, h: f64) -> Result<FrameBox, String> {
    let mut taken: Vec<FrameBox> = {
        let pg = p.page(page).map_err(|e| e.to_string())?;
        pg.frames().iter().filter_map(|f| pg.node(f).and_then(|n| n.frame)).collect()
    };
    taken.extend(
        p.tasks()
            .into_iter()
            .filter(|t| t.id != own && t.page.as_deref() == Some(page))
            .filter(|t| matches!(t.status, TaskStatus::Queued | TaskStatus::Running))
            .filter_map(|t| t.slot),
    );
    Ok(tasks::free_slot(&taken, w, h))
}

/// Whether a card asks for a mobile screen (its slot is then phone-sized), as the runner decides.
pub fn wants_phone(title: &str, brief: &str) -> bool {
    let text = format!("{title} {brief}").to_lowercase();
    let words: Vec<&str> = text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    words.iter().any(|w| matches!(*w, "mobile" | "phone" | "iphone" | "android"))
        || words.windows(2).any(|p| p == ["ios", "app"])
}

#[tauri::command]
#[specta::specta]
pub fn tasks_list(ws: Ws<'_>, project: String) -> Result<Vec<Task>, String> {
    ws.with(&project, |p| Ok(p.tasks()))
}

/// Adds or edits a card as the user.
#[tauri::command]
#[specta::specta]
pub fn task_put(app: AppHandle, ws: Ws<'_>, cm: Cm<'_>, project: String, task: Task) -> Result<Task, String> {
    cm.ensure_can_edit_nodes(&project)?;
    let t = ws.with(&project, |p| p.put_task(task, USER))?;
    changed(&app, &project);
    Ok(t)
}

#[tauri::command]
#[specta::specta]
pub fn task_remove(app: AppHandle, ws: Ws<'_>, cm: Cm<'_>, project: String, id: String) -> Result<(), String> {
    cm.ensure_can_edit_nodes(&project)?;
    ws.with(&project, |p| p.remove_task(&id, USER))?;
    changed(&app, &project);
    Ok(())
}

/// A failed or finished card goes back in the queue.
#[tauri::command]
#[specta::specta]
pub fn task_retry(app: AppHandle, ws: Ws<'_>, cm: Cm<'_>, project: String, id: String) -> Result<Task, String> {
    cm.ensure_can_edit_nodes(&project)?;
    let t = ws.with(&project, |p| p.move_task(&id, USER, |t, now| Ok(tasks::retry(t, now))))?;
    changed(&app, &project);
    Ok(t)
}

/// Before an agent starts on a card: pins its page and reserves the ghost frame where it will land.
#[tauri::command]
#[specta::specta]
#[allow(clippy::too_many_arguments)] // a Tauri command: arguments are the IPC payload
pub fn task_place(
    app: AppHandle,
    ws: Ws<'_>,
    cm: Cm<'_>,
    project: String,
    id: String,
    page: String,
    w: f64,
    h: f64,
) -> Result<Task, String> {
    cm.ensure_can_edit_nodes(&project)?;
    let t = ws.with(&project, |p| {
        let mut t = p.task(&id).ok_or_else(|| beryl_core::project::ProjectError::Invalid(format!("no task {id}")))?;
        let page = t.page.clone().unwrap_or(page);
        if t.slot.is_none() {
            t.slot = Some(place(p, &page, &id, w.clamp(1.0, 20_000.0), h.clamp(1.0, 50_000.0)).map_err(beryl_core::project::ProjectError::Invalid)?);
        }
        t.page = Some(page);
        p.put_task(t, USER)
    })?;
    changed(&app, &project);
    Ok(t)
}

/// Hands a card to the agent turn that will do it (`agent:<client>`), as `claim_task` would.
#[tauri::command]
#[specta::specta]
pub fn task_assign(app: AppHandle, ws: Ws<'_>, cm: Cm<'_>, project: String, id: String, owner: String) -> Result<Task, String> {
    cm.ensure_can_edit_nodes(&project)?;
    let t = ws.with(&project, |p| p.move_task(&id, &owner, |t, now| tasks::claim(t, &owner, now)))?;
    changed(&app, &project);
    Ok(t)
}

/// In a room, reserves a queued card for this peer (`peer:<id>`) before an agent starts on it, so
/// two peers never run the same card (D-155). `stale` names a runner that has left the room.
#[tauri::command]
#[specta::specta]
pub fn task_reserve(
    app: AppHandle,
    ws: Ws<'_>,
    cm: Cm<'_>,
    project: String,
    id: String,
    runner: String,
    stale: Option<String>,
) -> Result<Task, String> {
    cm.ensure_can_edit_nodes(&project)?;
    let t = ws.with(&project, |p| {
        p.move_task(&id, USER, |t, now| tasks::reserve(t, &runner, stale.as_deref(), now))
    })?;
    changed(&app, &project);
    Ok(t)
}

/// When an agent's turn ends without `complete_task`: done if it changed the canvas, else failed.
#[tauri::command]
#[specta::specta]
#[allow(clippy::too_many_arguments)] // a Tauri command: arguments are the IPC payload
pub fn task_settle(
    app: AppHandle,
    ws: Ws<'_>,
    cm: Cm<'_>,
    project: String,
    id: String,
    owner: String,
    failed: bool,
    note: Option<String>,
) -> Result<Option<Task>, String> {
    cm.ensure_can_edit_nodes(&project)?;
    let t = ws.with(&project, |p| {
        Ok(match p.task(&id) {
            Some(t) if t.status == TaskStatus::Running && t.assignee.as_deref() == Some(owner.as_str()) => {
                Some(p.move_task(&id, &owner, |t, now| tasks::complete(t, &owner, vec![], note, failed, now))?)
            }
            _ => None,
        })
    })?;
    if t.is_some() {
        changed(&app, &project);
    }
    Ok(t)
}

/// Claims still in force, for the canvas outlines.
#[tauri::command]
#[specta::specta]
pub fn claims_list(ws: Ws<'_>, project: String) -> Result<Vec<Claim>, String> {
    ws.with(&project, |p| Ok(p.claims()))
}

#[cfg(test)]
mod tests {
    #[test]
    fn phone_cards_are_told_apart() {
        assert!(super::wants_phone("Pricing page", "for the iPhone"));
        assert!(super::wants_phone("Onboarding, iOS app", ""));
        assert!(!super::wants_phone("Telephone directory", "desktop"));
        assert!(!super::wants_phone("Dashboard", ""));
    }
}
