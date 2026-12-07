// SPDX-License-Identifier: AGPL-3.0-only
//! Step 6 — Direct-mode and ACP in-app agent harness (BUILD §6, D-012).

pub mod adapters;
pub mod job;
pub mod manager;

use std::sync::Arc;

use tauri::AppHandle;

pub use manager::{AgentManager, AgentManagerStatus, AgentTurnAck, AgentTurnEvent, AgentTurnRequest};

#[tauri::command]
#[specta::specta]
pub fn agent_send(
    app: AppHandle,
    mgr: tauri::State<'_, Arc<AgentManager>>,
    req: AgentTurnRequest,
) -> Result<AgentTurnAck, String> {
    mgr.start_turn(app, req)
}

#[tauri::command]
#[specta::specta]
pub fn agent_cancel(mgr: tauri::State<'_, Arc<AgentManager>>, turn_id: String) -> bool {
    mgr.cancel(&turn_id)
}

#[tauri::command]
#[specta::specta]
pub fn agent_sessions_status(mgr: tauri::State<'_, Arc<AgentManager>>) -> AgentManagerStatus {
    mgr.status()
}

#[tauri::command]
#[specta::specta]
pub fn agent_sign_in(agent_id: String) -> Result<(), String> {
    adapters::launch_sign_in_terminal(&agent_id)
}
