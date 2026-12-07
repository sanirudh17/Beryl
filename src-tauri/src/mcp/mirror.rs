// SPDX-License-Identifier: AGPL-3.0-only
//! Paper Mirror-inspired read-only live loopback preview server for frames.
//!
//! Binds on `127.0.0.1:0` lazily on first use. Each mirrored frame receives a random token URL
//! (`http://127.0.0.1:<port>/mirror/<token>`). A lightweight shell page polls `/rev` every 750 ms
//! and swaps the sandboxed preview iframe only when the frame revision changes, so browser tabs
//! stay live as you and your coding agents edit on the canvas.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{Html, IntoResponse, Response};
use axum::routing::get;
use rand::Rng as _;
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{AppHandle, Manager};

use super::frame;
use crate::documents::Workspace;

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct MirrorInfo {
    pub url: String,
    pub raw_url: String,
    pub frame: String,
    pub width: f64,
    pub height: f64,
}

#[derive(Clone)]
struct Target {
    project: String,
    page: String,
    frame: String,
}

#[derive(Default)]
pub struct MirrorHub {
    port: Mutex<Option<u16>>,
    tokens: Mutex<HashMap<String, Target>>,
    by_key: Mutex<HashMap<(String, String, String), String>>,
}

#[derive(Clone)]
struct ServerState {
    app: AppHandle,
    hub: Arc<MirrorHub>,
}

fn rand_token() -> String {
    let bytes: [u8; 12] = rand::rng().random();
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

impl MirrorHub {
    pub async fn ensure_mirror(
        self: &Arc<Self>,
        app: &AppHandle,
        project: String,
        page: String,
        frame_id: String,
    ) -> Result<MirrorInfo, String> {
        // Validate that the frame exists right away and get its dimensions.
        let doc = frame::document(app, &project, &page, &frame_id)?;
        let port = self.ensure_server(app).await?;
        let key = (project.clone(), page.clone(), frame_id.clone());
        let token = {
            let mut by_key = self.by_key.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(existing) = by_key.get(&key) {
                existing.clone()
            } else {
                let tok = rand_token();
                by_key.insert(key, tok.clone());
                self.tokens
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .insert(tok.clone(), Target { project, page, frame: frame_id.clone() });
                tok
            }
        };
        Ok(MirrorInfo {
            url: format!("http://127.0.0.1:{port}/mirror/{token}"),
            raw_url: format!("http://127.0.0.1:{port}/mirror/{token}/raw"),
            frame: frame_id,
            width: doc.w,
            height: doc.h,
        })
    }

    async fn ensure_server(self: &Arc<Self>, app: &AppHandle) -> Result<u16, String> {
        if let Some(p) = *self.port.lock().unwrap_or_else(|e| e.into_inner()) {
            return Ok(p);
        }
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .map_err(|e| format!("bind mirror server: {e}"))?;
        let port = listener.local_addr().map_err(|e| e.to_string())?.port();
        {
            let mut guard = self.port.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(existing) = *guard {
                return Ok(existing);
            }
            *guard = Some(port);
        }
        let state = ServerState { app: app.clone(), hub: self.clone() };
        let router = Router::new()
            .route("/mirror/{token}", get(serve_shell))
            .route("/mirror/{token}/raw", get(serve_raw))
            .route("/mirror/{token}/rev", get(serve_rev))
            .with_state(state);
        tracing::info!(port, "Beryl live mirror listening");
        tauri::async_runtime::spawn(async move {
            if let Err(err) = axum::serve(listener, router).await {
                tracing::warn!(%err, "mirror server stopped");
            }
        });
        Ok(port)
    }

    fn lookup(&self, token: &str) -> Option<Target> {
        self.tokens.lock().unwrap_or_else(|e| e.into_inner()).get(token).cloned()
    }
}

async fn serve_raw(State(st): State<ServerState>, Path(token): Path<String>) -> Response {
    let Some(t) = st.hub.lookup(&token) else {
        return (StatusCode::NOT_FOUND, "Mirror token not found").into_response();
    };
    match frame::document(&st.app, &t.project, &t.page, &t.frame) {
        Ok(doc) => Html(doc.html).into_response(),
        Err(e) => (StatusCode::NOT_FOUND, e).into_response(),
    }
}

async fn serve_rev(State(st): State<ServerState>, Path(token): Path<String>) -> Response {
    let Some(t) = st.hub.lookup(&token) else {
        return (StatusCode::NOT_FOUND, "0").into_response();
    };
    let ws = st.app.state::<Arc<Workspace>>();
    let rev = ws
        .with(&t.project, |p| Ok(p.page(&t.page)?.rev(&t.frame)))
        .unwrap_or(0);
    rev.to_string().into_response()
}

async fn serve_shell(State(st): State<ServerState>, Path(token): Path<String>) -> Response {
    let Some(t) = st.hub.lookup(&token) else {
        return (StatusCode::NOT_FOUND, "Mirror token not found").into_response();
    };
    let Ok(doc) = frame::document(&st.app, &t.project, &t.page, &t.frame) else {
        return (StatusCode::NOT_FOUND, "Frame not found").into_response();
    };
    let w = doc.w.round() as i64;
    let h = doc.h.round() as i64;
    let shell = format!(
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Beryl Mirror · {w}×{h}</title>
<style>
  html,body{{margin:0;min-height:100vh;background:#0e1014;color:#e5e7eb;font-family:system-ui,-apple-system,sans-serif;display:flex;flex-direction:column;align-items:center;padding:24px;box-sizing:border-box}}
  header{{width:min({w}px,100%);display:flex;align-items:center;justify-content:space-between;margin-bottom:14px;font-size:12px;color:#9ca3af}}
  .dot{{display:inline-block;width:7px;height:7px;border-radius:999px;background:#34d399;margin-right:7px}}
  iframe{{width:{w}px;height:{h}px;max-width:100%;border:0;border-radius:10px;background:#fff;box-shadow:0 20px 60px rgba(0,0,0,.45)}}
</style>
</head>
<body>
<header><span><span class="dot"></span>Beryl Live Mirror</span><span>{w} × {h}</span></header>
<iframe id="f" sandbox="allow-same-origin" src="/mirror/{token}/raw"></iframe>
<script>
let last = "";
setInterval(async () => {{
  try {{
    const r = await fetch("/mirror/{token}/rev", {{ cache: "no-store" }});
    if (!r.ok) return;
    const rev = await r.text();
    if (last && rev !== last) document.getElementById("f").src = "/mirror/{token}/raw?r=" + encodeURIComponent(rev);
    last = rev;
  }} catch {{}}
}}, 750);
</script>
</body>
</html>"#
    );
    Html(shell).into_response()
}
