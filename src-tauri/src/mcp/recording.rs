// SPDX-License-Identifier: AGPL-3.0-only
//! `watch_recording` (D-271): a screen recording as the moments where something changed, for an
//! agent to learn a flow, a look or a motion from. It is read in a hidden window with the web
//! view's own decoder, so nothing is installed and nothing leaves the computer.

use std::path::Path;
use std::time::{Duration, Instant};

use base64::Engine;
use serde_json::{Value, json};

use crate::render::Loaded;

const JS: &str = include_str!("recording.js");
/// Under the time limit agents put on one call.
const LIMIT: Duration = Duration::from_secs(50);

pub struct Seen {
    pub sheets: Vec<Vec<u8>>,
    pub info: Value,
}

struct Open(String);
impl Drop for Open {
    fn drop(&mut self) {
        crate::media::close(&self.0);
    }
}

pub async fn watch(loaded: &Loaded, path: &Path, from: Option<f64>, to: Option<f64>, frames: u32, even: bool) -> Result<Seen, String> {
    let open = Open(crate::media::open(path));
    let arg = json!({"url": format!("{}/video/{}", crate::media::BASE, open.0), "from": from, "to": to, "frames": frames, "even": even, "budget": 25_000});
    let js = &JS[JS.find("(arg) =>").ok_or("the recording script is broken")?..];
    loaded.eval(&format!("(({js})({arg}), true)")).await?;
    let t0 = Instant::now();
    loop {
        if loaded.eval("window.__rec.done").await? == json!(true) {
            break;
        }
        if t0.elapsed() > LIMIT {
            return Err("the recording took too long to read; pass from and to for a shorter part".into());
        }
        tokio::time::sleep(Duration::from_millis(80)).await;
    }
    let info = loaded.eval("({ error: window.__rec.error, info: window.__rec.info, n: window.__rec.sheets.length })").await?;
    if let Some(e) = info["error"].as_str() {
        return Err(e.to_owned());
    }
    let mut sheets = Vec::new();
    for i in 0..info["n"].as_u64().unwrap_or(0) {
        let b = loaded.eval(&format!("window.__rec.sheets[{i}]")).await?;
        sheets.push(base64::engine::general_purpose::STANDARD.decode(b.as_str().unwrap_or_default()).map_err(|e| e.to_string())?);
    }
    loaded.eval("(window.__rec = null, true)").await?;
    Ok(Seen { sheets, info: info["info"].clone() })
}
