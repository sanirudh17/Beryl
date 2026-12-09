// SPDX-License-Identifier: AGPL-3.0-only
//! Figma import and export (step 13). Filled in by the Figma milestones.

use beryl_core::scene::SceneReport;
use tauri::AppHandle;

pub async fn export_fig(_app: &AppHandle, _project: &str, _page: &str, _frames: &[(String, String)]) -> Result<(Vec<u8>, SceneReport), String> {
    Err(".fig export is not available yet".into())
}
