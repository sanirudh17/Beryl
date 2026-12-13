// SPDX-License-Identifier: AGPL-3.0-only
//! Step 6 — Direct-mode and ACP in-app agent harness (BUILD §6, D-012).

pub mod acp;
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

/// Starts the agent ahead of the first message (the dock's message box got focus), so the
/// message skips the start-up. Returns whether one was started.
#[tauri::command]
#[specta::specta]
pub async fn agent_prewarm(
    app: AppHandle,
    mgr: tauri::State<'_, Arc<AgentManager>>,
    agent_id: String,
    project_dir: Option<String>,
) -> Result<bool, String> {
    let mgr = mgr.inner().clone();
    mgr.prewarm(app, agent_id, project_dir).await
}

/// Answers a permission card: the option the user chose, or none to decline.
#[tauri::command]
#[specta::specta]
pub fn agent_permission(
    mgr: tauri::State<'_, Arc<AgentManager>>,
    turn_id: String,
    request_id: String,
    option_id: Option<String>,
) -> bool {
    mgr.answer_permission(&turn_id, &request_id, option_id)
}

/// Which agents speak ACP here, natively or through an installed registry adapter.
#[tauri::command]
#[specta::specta]
pub async fn acp_support(app: AppHandle) -> Vec<acp::AcpSupport> {
    // Off the UI thread: it reads each adapter's install folder (D-203).
    tauri::async_runtime::spawn_blocking(move || acp::support(&app))
        .await
        .unwrap_or_default()
}

/// Installs an agent's ACP adapter from the ACP Registry (npm). The UI asks first.
#[tauri::command]
#[specta::specta]
pub async fn acp_install(app: AppHandle, agent_id: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || acp::install(&app, &agent_id))
        .await
        .map_err(|e| e.to_string())?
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
