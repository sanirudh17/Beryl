// SPDX-License-Identifier: AGPL-3.0-only
//! `beryl-media`: large files for Beryl's own windows without passing through JSON. The speech
//! model's files (D-270), and screen recordings in and out (D-271). Pages from the web that open
//! in Beryl's preview window get nothing here.

use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

use tauri::http::{Method, Request, Response, StatusCode, header};
use tauri::{AppHandle, Manager};

pub const SCHEME: &str = "beryl-media";
#[cfg(any(windows, target_os = "android"))]
pub const BASE: &str = "http://beryl-media.localhost";
#[cfg(not(any(windows, target_os = "android")))]
pub const BASE: &str = "beryl-media://localhost";

const MAX_RECORDING: usize = 300 * 1024 * 1024;
const PIECE: u64 = 4 * 1024 * 1024;

static VIDEOS: LazyLock<Mutex<HashMap<String, PathBuf>>> = LazyLock::new(Mutex::default);

/// An address for one video, good until `close`.
pub fn open(path: &Path) -> String {
    let t = beryl_core::id::token(16);
    VIDEOS.lock().unwrap_or_else(|e| e.into_inner()).insert(t.clone(), path.to_owned());
    t
}

pub fn close(token: &str) {
    VIDEOS.lock().unwrap_or_else(|e| e.into_inner()).remove(token);
}

/// Where recordings dropped into a chat are kept.
pub fn recordings(app: &AppHandle) -> Option<PathBuf> {
    std::env::var_os("BERYL_DATA_DIR").map(PathBuf::from).or_else(|| app.path().app_data_dir().ok()).map(|d| d.join("recordings"))
}

fn reply(status: StatusCode, kind: &str, body: Vec<u8>) -> Response<Vec<u8>> {
    Response::builder().status(status).header(header::CONTENT_TYPE, kind).header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*").body(body).unwrap_or_default()
}

fn no(status: StatusCode, why: &str) -> Response<Vec<u8>> {
    reply(status, "text/plain", why.as_bytes().to_vec())
}

/// `bytes=a-b` as a span of a file `len` long, at most a piece.
fn span(range: &str, len: u64) -> Option<(u64, u64)> {
    let (a, b) = range.strip_prefix("bytes=")?.split_once('-')?;
    let from = if a.is_empty() { len.checked_sub(b.parse().ok()?)? } else { a.parse().ok()? };
    let to = if a.is_empty() || b.is_empty() { len.checked_sub(1)? } else { b.parse::<u64>().ok()?.min(len.checked_sub(1)?) };
    (from <= to).then(|| (from, to.min(from + PIECE - 1)))
}

fn video(token: &str, range: Option<&str>) -> std::io::Result<Response<Vec<u8>>> {
    let Some(path) = VIDEOS.lock().unwrap_or_else(|e| e.into_inner()).get(token).cloned() else { return Ok(no(StatusCode::NOT_FOUND, "no such video")) };
    let mut f = std::fs::File::open(&path)?;
    let len = f.metadata()?.len();
    let Some((from, to)) = span(range.unwrap_or("bytes=0-"), len) else { return Ok(no(StatusCode::RANGE_NOT_SATISFIABLE, "bad range")) };
    let mut body = Vec::new();
    f.seek(SeekFrom::Start(from))?;
    f.take(to - from + 1).read_to_end(&mut body)?;
    let kind = match path.extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase().as_str() {
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        _ => "video/mp4",
    };
    let mut r = reply(StatusCode::PARTIAL_CONTENT, kind, body);
    let h = r.headers_mut();
    h.insert(header::ACCEPT_RANGES, header::HeaderValue::from_static("bytes"));
    if let Ok(v) = format!("bytes {from}-{to}/{len}").parse() {
        h.insert(header::CONTENT_RANGE, v);
    }
    Ok(r)
}

fn keep(app: &AppHandle, name: &str, body: &[u8]) -> Result<PathBuf, String> {
    if body.is_empty() || body.len() > MAX_RECORDING {
        return Err("a recording is at most 300 MB".into());
    }
    let ext = ["webm", "mov", "mp4"].into_iter().find(|e| name.to_ascii_lowercase().ends_with(e)).ok_or("a recording is an mp4, webm or mov file")?;
    let stem: String = name.rsplit_once('.').map_or(name, |n| n.0).chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).take(40).collect();
    let dir = recordings(app).ok_or("no data folder")?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let to = dir.join(format!("{}-{}.{ext}", stem.trim_matches('-'), beryl_core::id::token(5)));
    std::fs::write(&to, body).map_err(|e| e.to_string())?;
    Ok(to)
}

pub fn handle(app: &AppHandle, window: &str, req: &Request<Vec<u8>>) -> Response<Vec<u8>> {
    if window != "main" && !window.starts_with(crate::render::LABEL) {
        return no(StatusCode::FORBIDDEN, "not for this window");
    }
    let path = req.uri().path().trim_start_matches('/');
    match (req.method(), path.split_once('/')) {
        (&Method::GET, Some(("speech", name))) => match crate::speech::file(app, name).and_then(|p| std::fs::read(p).map_err(|e| e.to_string())) {
            Ok(b) => reply(StatusCode::OK, "application/octet-stream", b),
            Err(e) => no(StatusCode::NOT_FOUND, &e),
        },
        (&Method::GET, Some(("video", token))) => video(token, req.headers().get(header::RANGE).and_then(|v| v.to_str().ok())).unwrap_or_else(|e| no(StatusCode::NOT_FOUND, &e.to_string())),
        (&Method::POST, Some(("recording", name))) => match keep(app, name, req.body()) {
            Ok(p) => reply(StatusCode::OK, "text/plain", p.display().to_string().into_bytes()),
            Err(e) => no(StatusCode::BAD_REQUEST, &e),
        },
        _ => no(StatusCode::NOT_FOUND, "nothing here"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges() {
        assert_eq!(span("bytes=0-", 100), Some((0, 99)));
        assert_eq!(span("bytes=10-19", 100), Some((10, 19)));
        assert_eq!(span("bytes=-5", 100), Some((95, 99)));
        assert_eq!(span("bytes=0-", PIECE * 3), Some((0, PIECE - 1)));
        assert_eq!((span("bytes=100-", 100), span("bytes=0-", 0), span("x", 9)), (None, None, None));
    }
}
