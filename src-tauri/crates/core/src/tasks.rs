// SPDX-License-Identifier: AGPL-3.0-only
//! The task board (BUILD §9, Doop): cards the user queues and agents claim. Tasks live in the
//! project doc's `tasks` map, one JSON value per card, so they reach every peer in a room (step 9
//! multiplayer) and one person can queue work another person's agent picks up.

use crate::model::FrameBox;
use serde::{Deserialize, Serialize};
use specta::Type;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum TaskStatus {
    /// Waiting for an agent.
    Queued,
    /// An agent has claimed it and is working.
    Running,
    Done,
    /// The agent stopped without finishing; the card waits for a retry.
    Failed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub id: String,
    pub title: String,
    /// More detail for the agent than the title carries.
    #[serde(default)]
    pub brief: String,
    pub status: TaskStatus,
    /// The page the result belongs on; none for the page the board was opened on.
    #[serde(default)]
    pub page: Option<String>,
    /// Which agent should take it (`claude`, `codex`, …); none for whichever is chosen in the dock.
    #[serde(default)]
    pub agent: Option<String>,
    /// Designer, Critic, Systems, Copy or Layout (BUILD §9 roles).
    #[serde(default)]
    pub role: Option<String>,
    /// Variants of one brief share a group and sit side by side.
    #[serde(default)]
    pub group: Option<String>,
    /// The writer that claimed it (`agent:<client>`).
    #[serde(default)]
    pub assignee: Option<String>,
    /// Who queued it, for rooms ("Anirudh").
    #[serde(default)]
    pub owner: Option<String>,
    /// Where the result will land: the ghost frame on the canvas.
    #[serde(default)]
    pub slot: Option<FrameBox>,
    /// The frames the agent made.
    #[serde(default)]
    pub result: Vec<String>,
    /// The agent's closing note, or why it failed.
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub attempts: u32,
    #[specta(type = f64)]
    pub created: i64,
    #[specta(type = f64)]
    pub updated: i64,
}

/// Why a task cannot move.
#[derive(Debug, thiserror::Error, PartialEq)]
pub enum TaskError {
    #[error("no task {0}")]
    Missing(String),
    #[error("task {0} is {1}, not queued")]
    NotQueued(String, &'static str),
    #[error("task {0} belongs to {1}")]
    NotYours(String, String),
}

pub fn status_name(s: TaskStatus) -> &'static str {
    match s {
        TaskStatus::Queued => "queued",
        TaskStatus::Running => "running",
        TaskStatus::Done => "done",
        TaskStatus::Failed => "failed",
    }
}

/// `owner` takes a queued task. Claiming one you already hold is a no-op.
pub fn claim(mut t: Task, owner: &str, now: i64) -> Result<Task, TaskError> {
    match t.status {
        TaskStatus::Running if t.assignee.as_deref() == Some(owner) => Ok(t),
        TaskStatus::Queued => {
            t.status = TaskStatus::Running;
            t.assignee = Some(owner.to_owned());
            t.attempts += 1;
            t.updated = now;
            Ok(t)
        }
        s => Err(TaskError::NotQueued(t.id, status_name(s))),
    }
}

/// The assignee finishes a task, or gives it up as failed. A queued task can be completed by
/// whoever did it (an agent that skipped `claim_task`).
pub fn complete(
    mut t: Task,
    owner: &str,
    frames: Vec<String>,
    note: Option<String>,
    failed: bool,
    now: i64,
) -> Result<Task, TaskError> {
    if let Some(a) = &t.assignee
        && t.status == TaskStatus::Running
        && a != owner
    {
        return Err(TaskError::NotYours(t.id, a.clone()));
    }
    if !matches!(t.status, TaskStatus::Running | TaskStatus::Queued) {
        return Err(TaskError::NotQueued(t.id, status_name(t.status)));
    }
    t.status = if failed { TaskStatus::Failed } else { TaskStatus::Done };
    t.assignee = Some(owner.to_owned());
    if !frames.is_empty() {
        t.result = frames;
    }
    t.note = note.or(t.note);
    t.updated = now;
    Ok(t)
}

/// A failed or finished card goes back in the queue.
pub fn retry(mut t: Task, now: i64) -> Task {
    t.status = TaskStatus::Queued;
    t.assignee = None;
    t.note = None;
    t.updated = now;
    t
}

/// The first spot to the right of everything (frames and other ghosts), top-aligned, 120 px clear.
pub fn free_slot(taken: &[FrameBox], w: f64, h: f64) -> FrameBox {
    let right = taken.iter().map(|b| b.x + b.w).fold(f64::NEG_INFINITY, f64::max);
    let top = taken.iter().map(|b| b.y).fold(f64::INFINITY, f64::min);
    FrameBox {
        x: if right.is_finite() { right + 120.0 } else { 0.0 },
        y: if top.is_finite() { top } else { 0.0 },
        w,
        h,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task() -> Task {
        Task {
            id: "t1".into(),
            title: "Pricing page, dark".into(),
            brief: String::new(),
            status: TaskStatus::Queued,
            page: None,
            agent: None,
            role: None,
            group: None,
            assignee: None,
            owner: None,
            slot: None,
            result: vec![],
            note: None,
            attempts: 0,
            created: 1,
            updated: 1,
        }
    }

    #[test]
    fn claim_complete_and_retry() {
        let t = claim(task(), "agent:a", 2).unwrap();
        assert_eq!(t.status, TaskStatus::Running);
        assert_eq!(t.attempts, 1);
        // A second agent cannot take it, the holder can re-claim.
        assert_eq!(claim(t.clone(), "agent:b", 3), Err(TaskError::NotQueued("t1".into(), "running")));
        assert!(claim(t.clone(), "agent:a", 3).is_ok());
        assert!(matches!(complete(t.clone(), "agent:b", vec![], None, false, 3), Err(TaskError::NotYours(..))));
        let done = complete(t, "agent:a", vec!["f1".into()], Some("Made it".into()), false, 4).unwrap();
        assert_eq!(done.status, TaskStatus::Done);
        assert_eq!(done.result, vec!["f1".to_string()]);
        assert!(complete(done.clone(), "agent:a", vec![], None, false, 5).is_err());
        let again = retry(done, 6);
        assert_eq!(again.status, TaskStatus::Queued);
        assert_eq!(again.assignee, None);
        assert_eq!(claim(again, "agent:b", 7).unwrap().attempts, 2);
    }

    #[test]
    fn slots_go_right_of_everything() {
        assert_eq!(free_slot(&[], 1440.0, 1024.0), FrameBox { x: 0.0, y: 0.0, w: 1440.0, h: 1024.0 });
        let taken = [FrameBox { x: 0.0, y: 40.0, w: 100.0, h: 100.0 }, FrameBox { x: 300.0, y: 0.0, w: 50.0, h: 50.0 }];
        assert_eq!(free_slot(&taken, 10.0, 10.0), FrameBox { x: 470.0, y: 0.0, w: 10.0, h: 10.0 });
    }
}
