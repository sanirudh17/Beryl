// SPDX-License-Identifier: AGPL-3.0-only
//! The review layer's commands (step 11, D-166): comments in and out of the project document,
//! answers to agents' questions (`ask_user` waits here), per-change revert, and frames as they
//! were at a checkpoint for the change review.

use crate::collab::Cm;
use crate::documents::Workspace;
use beryl_core::review::{Comment, Reply};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};
use tauri::AppHandle;

type Ws<'a> = tauri::State<'a, Arc<Workspace>>;

const USER: &str = "user:local";

/// Questions agents are waiting on, by comment id.
static WAITING: LazyLock<Mutex<HashMap<String, tokio::sync::oneshot::Sender<String>>>> = LazyLock::new(Default::default);

/// Waits for the user's answer to a question comment (`ask_user`), up to `secs`.
pub async fn wait_for_answer(id: &str, secs: u64) -> Option<String> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    WAITING.lock().unwrap_or_else(|e| e.into_inner()).insert(id.to_owned(), tx);
    let out = tokio::time::timeout(std::time::Duration::from_secs(secs), rx).await.ok().and_then(Result::ok);
    WAITING.lock().unwrap_or_else(|e| e.into_inner()).remove(id);
    out
}

pub fn changed(app: &AppHandle, project: &str) {
    crate::design::changed(app, project, "comments");
}

#[tauri::command]
#[specta::specta]
pub fn comment_list(ws: Ws<'_>, project: String) -> Result<Vec<Comment>, String> {
    ws.with(&project, |p| Ok(p.comments()))
}

/// Adds or updates a comment (View guests' writes are dropped by the sync engine).
#[tauri::command]
#[specta::specta]
pub fn comment_put(app: AppHandle, ws: Ws<'_>, project: String, comment: Comment) -> Result<Comment, String> {
    let c = ws.with(&project, |p| p.put_comment(comment, USER))?;
    changed(&app, &project);
    Ok(c)
}

#[tauri::command]
#[specta::specta]
pub fn comment_remove(app: AppHandle, ws: Ws<'_>, project: String, id: String) -> Result<(), String> {
    ws.with(&project, |p| p.remove_comment(&id, USER))?;
    changed(&app, &project);
    Ok(())
}

/// Answers an agent's question: stored on the comment, and handed to the waiting agent.
#[tauri::command]
#[specta::specta]
pub fn comment_answer(app: AppHandle, ws: Ws<'_>, project: String, id: String, answer: String) -> Result<Comment, String> {
    let c = ws.with(&project, |p| {
        let mut c = p.comment(&id)?.ok_or_else(|| beryl_core::project::ProjectError::Invalid(format!("no comment {id}")))?;
        c.answer = Some(answer.clone());
        c.status = "resolved".into();
        c.replies.push(Reply { author: USER.into(), text: answer.clone(), at: beryl_core::store::now_ms() as f64 });
        p.put_comment(c, USER)
    })?;
    if let Some(tx) = WAITING.lock().unwrap_or_else(|e| e.into_inner()).remove(&id) {
        let _ = tx.send(answer);
    }
    changed(&app, &project);
    Ok(c)
}

/// The review as Markdown (hand-off notes first), for export and pull requests.
#[tauri::command]
#[specta::specta]
pub fn comment_markdown(ws: Ws<'_>, project: String) -> Result<String, String> {
    ws.with(&project, |p| {
        let comments = p.comments();
        let mut names: HashMap<String, String> = HashMap::new();
        for c in &comments {
            if let Ok(pg) = p.page(&c.page) {
                for id in [c.anchor.node.clone(), Some(c.anchor.frame.clone())].into_iter().flatten() {
                    if let Some(n) = pg.node(&id) {
                        // Named as the layers panel names it: its name, else its text, else its tag.
                        let text = beryl_core::components::text_of(&n).split_whitespace().collect::<Vec<_>>().join(" ");
                        let label = n.name.clone().unwrap_or_else(|| if text.is_empty() { format!("<{}>", n.tag) } else { text.chars().take(40).collect() });
                        names.insert(id.clone(), label);
                    }
                }
            }
        }
        let title = p.info().name.clone();
        Ok(beryl_core::review::markdown(&title, &comments, &|id| names.get(id).cloned().unwrap_or_else(|| format!("{id} (removed)"))))
    })
}

/// Change review: rejects some changes of a turn, keeping the rest.
#[tauri::command]
#[specta::specta]
pub fn checkpoint_revert_some(ws: Ws<'_>, cm: Cm<'_>, project: String, before: String, after: String, ids: Vec<String>) -> Result<(), String> {
    cm.ensure_can_edit_nodes(&project)?;
    ws.with(&project, |p| p.revert_some(&before, &after, &ids))
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct FrameAt {
    pub html: String,
    pub w: f64,
    pub h: f64,
}

/// A frame as it was at a checkpoint (change review's pictures).
#[tauri::command]
#[specta::specta]
pub fn checkpoint_frame_html(ws: Ws<'_>, project: String, checkpoint: String, frame: String) -> Result<Option<FrameAt>, String> {
    ws.with(&project, |p| Ok(p.frame_html_at(&checkpoint, &frame)?.map(|(html, b)| FrameAt { html, w: b.w, h: b.h })))
}
