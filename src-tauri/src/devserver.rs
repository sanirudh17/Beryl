// SPDX-License-Identifier: AGPL-3.0-only
//! The linked repo's dev server and app preview (step 12, milestone 3, D-169).
//!
//! Beryl starts the repo's dev command only when the user has allowed it (`allowDev`), keeps its
//! last output lines, finds the address it prints, and stops it (with its children) on request
//! and when Beryl quits. If the user already runs the app, a reachable dev URL is used as it is.
//! `preview` opens the app in a hidden window at the widths asked for and captures each one,
//! with what agents need to judge it: console errors, sideways overflow, the page title.

use crate::documents::Workspace;
use crate::render;
use regex::Regex;
use serde::{Deserialize, Serialize};
use specta::Type;
use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

const LOG_LINES: usize = 300;

struct Server {
    child: Child,
    pid: u32,
    command: String,
    started: Instant,
    log: Arc<Mutex<VecDeque<String>>>,
    url: Arc<Mutex<Option<String>>>,
    /// Kill-on-close job: if Beryl ends without quitting (a crash, a kill), Windows ends the
    /// server's whole tree with it.
    _job: Option<crate::harness::job::ProcessJob>,
}

static SERVERS: LazyLock<Mutex<HashMap<String, Server>>> = LazyLock::new(Mutex::default);
static PREVIEW: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

static URL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"https?://(?:localhost|127\.0\.0\.1|0\.0\.0\.0|\[::1?\]):\d{2,5}[^\s'\x22)]*").unwrap());
static ANSI: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\x1b\[[0-9;?]*[ -/]*[@-~]|\x1b\][^\x07]*\x07").unwrap());

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DevStatus {
    /// Beryl started it and it is still running.
    pub running: bool,
    /// Something answers at the URL (Beryl's server or the user's own).
    pub reachable: bool,
    pub url: Option<String>,
    pub command: Option<String>,
    #[specta(type = Option<f64>)]
    pub pid: Option<u32>,
    /// Seconds since Beryl started it.
    #[specta(type = Option<f64>)]
    pub uptime: Option<u64>,
    /// How it ended, when it stopped by itself.
    pub exited: Option<String>,
    pub log: Vec<String>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The first URL printed, with 0.0.0.0 made reachable.
pub fn find_url(line: &str) -> Option<String> {
    let clean = ANSI.replace_all(line, "");
    let m = URL.find(&clean)?;
    let u = m.as_str().trim_end_matches(['.', ',', ';']).replace("0.0.0.0", "localhost").replace("[::]", "localhost").replace("[::1]", "localhost");
    Some(u)
}

/// Something listens at the URL's host and port.
pub fn reachable(url: &str) -> bool {
    let Ok(u) = tauri::Url::parse(url) else { return false };
    let host = match u.host_str() {
        Some("localhost") | None => "127.0.0.1".to_owned(),
        Some(h) => h.trim_matches(['[', ']']).to_owned(),
    };
    let Some(port) = u.port_or_known_default() else { return false };
    let addrs: Vec<std::net::SocketAddr> = match format!("{host}:{port}").parse() {
        Ok(a) => vec![a],
        Err(_) => return false,
    };
    // Vite may listen on ::1 only, so try both loopbacks.
    let v6: std::net::SocketAddr = format!("[::1]:{port}").parse().expect("loopback");
    addrs.iter().chain(std::iter::once(&v6)).any(|a| std::net::TcpStream::connect_timeout(a, Duration::from_millis(300)).is_ok())
}

fn kill_tree(pid: u32) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = Command::new("taskkill").args(["/PID", &pid.to_string(), "/T", "/F"]).stdout(Stdio::null()).stderr(Stdio::null()).creation_flags(0x0800_0000).status();
    }
    #[cfg(not(windows))]
    {
        let _ = Command::new("kill").args(["-TERM", &format!("-{pid}")]).status();
        let _ = Command::new("kill").args(["-TERM", &pid.to_string()]).status();
    }
}

fn pump(r: impl std::io::Read + Send + 'static, log: Arc<Mutex<VecDeque<String>>>, url: Arc<Mutex<Option<String>>>) {
    std::thread::spawn(move || {
        for line in BufReader::new(r).lines().map_while(Result::ok) {
            let clean = ANSI.replace_all(&line, "").trim_end().to_owned();
            if clean.is_empty() {
                continue;
            }
            if lock(&url).is_none()
                && let Some(u) = find_url(&clean)
            {
                *lock(&url) = Some(u);
            }
            let mut l = lock(&log);
            if l.len() >= LOG_LINES {
                l.pop_front();
            }
            l.push_back(clean);
        }
    });
}

/// The state of the project's dev server; drops a server that has exited (keeping its log).
pub fn status(ws: &Workspace, project: &str, lines: usize) -> DevStatus {
    let link = ws.repo_link(project);
    let mut servers = lock(&SERVERS);
    let mut exited = None;
    if let Some(s) = servers.get_mut(project)
        && let Ok(Some(code)) = s.child.try_wait()
    {
        exited = Some(format!("exited with {code}"));
    }
    let (running, url, command, pid, uptime, log) = match servers.get(project) {
        Some(s) => {
            let l = lock(&s.log);
            let log = l.iter().skip(l.len().saturating_sub(lines)).cloned().collect();
            (exited.is_none(), lock(&s.url).clone(), Some(s.command.clone()), Some(s.pid), Some(s.started.elapsed().as_secs()), log)
        }
        None => (false, None, None, None, None, vec![]),
    };
    if exited.is_some() {
        // Keep the log for one more look, then forget the server on the next start.
        if let Some(s) = servers.get_mut(project) {
            s.pid = 0;
        }
    }
    let url = url.or_else(|| link.as_ref().and_then(|l| l.dev_url.clone()));
    let reachable = url.as_deref().is_some_and(reachable);
    DevStatus { running, reachable, url, command: command.or_else(|| link.and_then(|l| l.dev_command)), pid: pid.filter(|p| *p != 0), uptime, exited, log }
}

/// Starts the dev command (with consent: "Run the dev server", or an agent with full access,
/// D-232) and waits up to `wait` for its URL to answer.
pub async fn start(ws: &Workspace, project: &str, wait: Duration, full: bool) -> Result<DevStatus, String> {
    let link = crate::repo::linked(ws, project)?;
    let now = status(ws, project, 40);
    if now.running || now.reachable {
        return Ok(now);
    }
    if !link.allow_dev && !full {
        return Err("the user has not allowed Beryl to run this repo's dev server. Ask them to tick \"Run the dev server\" under Linked repo in the Code tab, or to start the app themselves and set its URL there, or to give agents full access.".into());
    }
    let command = link.dev_command.clone().filter(|c| !c.trim().is_empty()).ok_or("the linked repo has no dev command; set one under Linked repo in the Code tab")?;
    {
        let mut servers = lock(&SERVERS);
        if let Some(mut old) = servers.remove(project) {
            let _ = old.child.try_wait();
        }
        let mut cmd = if cfg!(windows) {
            let mut c = Command::new("cmd");
            c.args(["/D", "/S", "/C", &command]);
            c
        } else {
            let mut c = Command::new("sh");
            c.args(["-c", &command]);
            c
        };
        cmd.current_dir(&link.path).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        // The app's own git and colour settings stay out; nothing opens a browser.
        for (k, _) in std::env::vars_os() {
            if k.to_string_lossy().starts_with("GIT_") {
                cmd.env_remove(&k);
            }
        }
        cmd.env("BROWSER", "none").env("FORCE_COLOR", "0").env("NO_COLOR", "1").env("CI", "1");
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        let mut child = cmd.spawn().map_err(|e| format!("could not run {command}: {e}"))?;
        let job = crate::harness::job::ProcessJob::new().ok().filter(|_j| {
            #[cfg(windows)]
            {
                use std::os::windows::io::AsRawHandle;
                _j.assign_raw_handle(child.as_raw_handle()).is_ok()
            }
            #[cfg(not(windows))]
            true
        });
        let log = Arc::new(Mutex::new(VecDeque::new()));
        let url = Arc::new(Mutex::new(None));
        if let Some(o) = child.stdout.take() {
            pump(o, log.clone(), url.clone());
        }
        if let Some(e) = child.stderr.take() {
            pump(e, log.clone(), url.clone());
        }
        let pid = child.id();
        servers.insert(project.to_owned(), Server { child, pid, command: command.clone(), started: Instant::now(), log, url, _job: job });
    }
    let deadline = Instant::now() + wait;
    loop {
        tokio::time::sleep(Duration::from_millis(250)).await;
        let s = status(ws, project, 40);
        if s.reachable || s.exited.is_some() || Instant::now() > deadline {
            if s.reachable
                && let Some(u) = &s.url
                && link.dev_url.as_deref() != Some(u)
            {
                let mut l = link.clone();
                l.dev_url = Some(u.clone());
                let _ = ws.set_repo_link(project, Some(&l));
            }
            return Ok(s);
        }
    }
}

pub fn stop(project: &str) -> bool {
    match lock(&SERVERS).remove(project) {
        Some(mut s) => {
            kill_tree(s.pid);
            let _ = s.child.kill();
            let _ = s.child.wait();
            true
        }
        None => false,
    }
}

/// Every server Beryl started, stopped (on quit).
pub fn stop_all() {
    let all: Vec<String> = lock(&SERVERS).keys().cloned().collect();
    for p in all {
        stop(&p);
    }
}

/// The app's URL: Beryl's running server, a reachable configured URL, or a new server.
pub async fn ensure(ws: &Workspace, project: &str, full: bool) -> Result<String, String> {
    let s = status(ws, project, 0);
    if s.reachable
        && let Some(u) = s.url
    {
        return Ok(u);
    }
    let s = start(ws, project, Duration::from_secs(90), full).await?;
    match (s.reachable, s.url) {
        (true, Some(u)) => Ok(u),
        _ => Err(format!(
            "the dev server did not answer{}. Its last lines:\n{}",
            s.exited.map(|e| format!(" ({e})")).unwrap_or_default(),
            s.log.iter().rev().take(15).rev().cloned().collect::<Vec<_>>().join("\n")
        )),
    }
}

/// What the preview saw at one width.
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Shot {
    #[specta(type = f64)]
    pub width: u32,
    #[specta(type = f64)]
    pub height: u32,
    /// The page is wider than the viewport (sideways scrolling), and by how much.
    #[specta(type = f64)]
    pub overflow: u32,
    /// Elements that stick out past the right edge (selector-ish names), at most five.
    pub wide: Vec<String>,
    #[serde(skip)]
    pub png: Vec<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub url: String,
    pub title: String,
    pub errors: Vec<String>,
    pub shots: Vec<Shot>,
}

const HOOK: &str = r#"(() => { window.__berylErrors = []; const keep = (m) => { if (window.__berylErrors.length < 20) window.__berylErrors.push(String(m).slice(0, 300)) }; const ce = console.error.bind(console); console.error = (...a) => { keep(a.map((x) => (x && x.message) || x).join(' ')); ce(...a) }; addEventListener('error', (e) => keep(e.message || 'error loading ' + ((e.target && (e.target.src || e.target.href)) || 'a resource')), true); addEventListener('unhandledrejection', (e) => keep('unhandled rejection: ' + ((e.reason && e.reason.message) || e.reason))) })()"#;

const MEASURE: &str = r#"(() => { const vw = innerWidth; const sw = document.documentElement.scrollWidth; const wide = []; if (sw > vw + 1) { for (const el of document.body.querySelectorAll('*')) { const r = el.getBoundingClientRect(); if (r.right > vw + 1 && r.width > 0 && getComputedStyle(el).position !== 'fixed') { const p = el.parentElement && el.parentElement.getBoundingClientRect(); if (!p || p.right <= vw + 1) { wide.push(el.tagName.toLowerCase() + (el.id ? '#' + el.id : '') + (typeof el.className === 'string' && el.className.trim() ? '.' + el.className.trim().split(/\s+/).slice(0, 3).join('.') : '') + ' (' + Math.round(r.right - vw) + 'px)'); if (wide.length >= 5) break } } } } return JSON.stringify({ overflow: Math.max(0, sw - vw), wide, height: Math.min(document.documentElement.scrollHeight, 8000), title: document.title }) })()"#;

async fn wait_until(w: &tauri::WebviewWindow, expr: &str, limit: Duration) -> Result<(), String> {
    let start = Instant::now();
    let check = format!("(() => {{ try {{ return !!({expr}) }} catch (e) {{ return false }} }})()");
    loop {
        if render::platform::eval_json(w, &check).await.unwrap_or_default() == "true" {
            return Ok(());
        }
        if start.elapsed() > limit {
            return Err("the app did not finish loading in time".into());
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

fn json_str(raw: &str) -> Result<serde_json::Value, String> {
    let text: String = serde_json::from_str(raw).map_err(|e| e.to_string())?;
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

/// The app at `url` in the hidden window, loaded, at `width` × `height`.
async fn open(app: &AppHandle, url: &str, width: u32, height: u32) -> Result<tauri::WebviewWindow, String> {
    const LABEL: &str = "beryl-preview";
    if let Some(old) = app.get_webview_window(LABEL) {
        let _ = old.destroy();
    }
    let u = tauri::Url::parse(url).map_err(|e| format!("{url} is not an address: {e}"))?;
    let origin = u.origin();
    let w = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::External(u.clone()))
        .additional_browser_args(crate::BROWSER_ARGS)
        .title("Beryl preview")
        .visible(false)
        .skip_taskbar(true)
        .decorations(false)
        .focused(false)
        .inner_size(width as f64, height as f64)
        .initialization_script(HOOK)
        // The preview stays on the app: links elsewhere and new windows go nowhere.
        .on_navigation(move |n| n.origin() == origin)
        .on_new_window(|_, _| tauri::webview::NewWindowResponse::Deny)
        .build()
        .map_err(|e| e.to_string())?;
    let ready = async {
        render::platform::prepare(&w, width as f64, height as f64, 1.0)?;
        wait_until(&w, "document.readyState === 'complete' && document.body && document.body.children.length > 0", Duration::from_secs(45)).await?;
        tokio::time::sleep(Duration::from_millis(700)).await;
        let _ = wait_until(&w, "(document.fonts ? document.fonts.status === 'loaded' : true)", Duration::from_secs(4)).await;
        Ok::<_, String>(())
    }
    .await;
    match ready {
        Ok(()) => Ok(w),
        Err(e) => {
            let _ = w.destroy();
            Err(e)
        }
    }
}

/// A section of the running app as HTML with inline styles (D-170).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Pulled {
    pub html: String,
    pub width: f64,
    pub height: f64,
    pub title: String,
    pub images: u32,
    pub notes: Vec<String>,
}

const PULL: &str = include_str!("pull.js");

static RGB: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"rgb\((\d{1,3}), (\d{1,3}), (\d{1,3})\)").unwrap());

/// Colours that are exactly a colour token's (light) value become `var(--token)`, so a pulled
/// section stays tied to the design system. `tokens` is [name, value]. Returns how many changed.
pub fn tokenize_colors(html: &str, tokens: &[(String, String)]) -> (String, usize) {
    let mut by_rgb: HashMap<[u8; 3], &str> = HashMap::new();
    for (name, value) in tokens {
        if let Some(c) = beryl_core::taste::rgb(value.trim())
            && value.trim().starts_with('#')
        {
            by_rgb.entry([c[0] as u8, c[1] as u8, c[2] as u8]).or_insert(name);
        }
    }
    let mut n = 0;
    let out = RGB.replace_all(html, |m: &regex::Captures| {
        let px = |i: usize| m[i].parse::<u16>().ok().filter(|v| *v <= 255).map(|v| v as u8);
        match (px(1), px(2), px(3)) {
            (Some(r), Some(g), Some(b)) if by_rgb.contains_key(&[r, g, b]) => {
                n += 1;
                format!("var(--{})", by_rgb[&[r, g, b]])
            }
            _ => m[0].to_owned(),
        }
    });
    (out.into_owned(), n)
}

/// Reads the element matching `selector` at `width` from the app at `url`.
pub async fn pull(app: &AppHandle, url: &str, selector: &str, width: u32) -> Result<Pulled, String> {
    let _guard = PREVIEW.lock().await;
    let w = open(app, url, width, 900).await?;
    let result = async {
        let script = PULL.replace("SELECTOR", &serde_json::to_string(selector).map_err(|e| e.to_string())?);
        render::platform::eval_json(&w, &format!("(() => {{ window.__berylPull = null; {script}; return true }})()")).await?;
        wait_until(&w, "window.__berylPull !== null && window.__berylPull !== undefined", Duration::from_secs(40)).await.map_err(|_| "reading the section took too long".to_owned())?;
        let raw = render::platform::eval_json(&w, "window.__berylPull").await?;
        let v = json_str(&raw)?;
        if let Some(e) = v.get("error").and_then(|e| e.as_str()) {
            return Err(e.to_owned());
        }
        serde_json::from_value::<Pulled>(v).map_err(|e| e.to_string())
    }
    .await;
    let _ = w.destroy();
    result
}

const CAPTURE: &str = include_str!("capture.js");

/// One theme of a captured component (D-200).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CaptureRun {
    pub html: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub title: String,
    pub theme: Option<String>,
    pub ground: String,
    #[serde(rename = "hasDark")]
    pub has_dark: bool,
    pub keyframes: u32,
    pub pseudo: u32,
    pub states: Vec<serde_json::Value>,
    pub images: u32,
    pub notes: Vec<String>,
}

/// A component demo captured from a live page, with pictures of the original and of the draft.
#[derive(Debug, Clone)]
pub struct Captured {
    pub light: CaptureRun,
    pub dark: Option<CaptureRun>,
    /// Sanitiser losses: anything here means the draft is not canvas-ready as is.
    pub dropped: Vec<String>,
    /// 0–100: how close the draft's picture is to the original's (light theme).
    pub similarity: u32,
    pub dark_similarity: Option<u32>,
    pub original_png: Vec<u8>,
    pub result_png: Vec<u8>,
}

async fn capture_run(w: &tauri::WebviewWindow, selector: Option<&str>, theme: Option<&str>) -> Result<CaptureRun, String> {
    let args = serde_json::json!({"selector": selector, "theme": theme});
    let script = CAPTURE.replace("})(ARGS)", &format!("}})({args})"));
    render::platform::eval_json(w, &format!("(() => {{ window.__berylCapture = null; {script}; return true }})()")).await?;
    wait_until(w, "window.__berylCapture !== null && window.__berylCapture !== undefined", Duration::from_secs(60))
        .await
        .map_err(|_| "reading the component took too long".to_owned())?;
    let v = json_str(&render::platform::eval_json(w, "window.__berylCapture").await?)?;
    if let Some(e) = v.get("error").and_then(|e| e.as_str()) {
        return Err(e.to_owned());
    }
    serde_json::from_value(v).map_err(|e| e.to_string())
}

/// The picked element, in view, as a PNG of its box.
async fn shoot_element(w: &tauri::WebviewWindow, width: u32, run: &CaptureRun) -> Result<Vec<u8>, String> {
    let view_h = (run.height.ceil() as u32 + 80).clamp(600, 4000);
    render::platform::prepare(w, width as f64, view_h as f64, 1.0)?;
    tokio::time::sleep(Duration::from_millis(250)).await;
    let rect = json_str(&render::platform::eval_json(w, "(() => { const e = window.__berylCaptureEl; e.scrollIntoView({block: 'center', inline: 'center'}); const r = e.getBoundingClientRect(); return JSON.stringify({x: r.left, y: r.top, w: r.width, h: r.height}) })()").await?)?;
    tokio::time::sleep(Duration::from_millis(350)).await;
    let png = render::platform::capture(w).await?;
    let f = |k: &str| rect[k].as_f64().unwrap_or(0.0);
    crate::mcp::frame::crop(&png, f("x"), f("y"), f("w").max(1.0), f("h").max(1.0), 1.0)
}

/// 0–100 from the mean difference of two pictures as 64×64 greyscale thumbnails: 100 is the same
/// picture; each point of mean difference (in percent) costs four.
pub fn similarity(a: &[u8], b: &[u8]) -> Result<u32, String> {
    let load = |p: &[u8], n: u32| -> Result<image::GrayImage, String> {
        let img = image::load_from_memory(p).map_err(|e| e.to_string())?;
        Ok(img.resize_exact(n, n, image::imageops::FilterType::Triangle).to_luma8())
    };
    // The whole picture: a tint or ground off everywhere.
    let (x, y) = (load(a, 64)?, load(b, 64)?);
    let total: u64 = x.pixels().zip(y.pixels()).map(|(p, q)| (p[0] as i32 - q[0] as i32).unsigned_abs() as u64).sum();
    let whole = 100.0 - total as f64 / (64.0 * 64.0 * 255.0) * 100.0 * 4.0;
    // The ink: of the pixels that are not the ground in either picture (lines, labels, fills), the
    // share drawn alike. A chart that lost half its drawing scores half, however much white is
    // around it.
    let (x, y) = (load(a, 128)?, load(b, 128)?);
    let mut counts = [0u32; 256];
    for p in x.pixels() {
        counts[p[0] as usize] += 1;
    }
    let ground = counts.iter().enumerate().max_by_key(|(_, c)| **c).map_or(255, |(v, _)| v as i32);
    let (mut ink, mut alike) = (0u32, 0u32);
    for (p, q) in x.pixels().zip(y.pixels()) {
        let (p, q) = (p[0] as i32, q[0] as i32);
        if (p - ground).abs() > 12 || (q - ground).abs() > 12 {
            ink += 1;
            if (p - q).abs() <= 32 {
                alike += 1;
            }
        }
    }
    let drawn = if ink == 0 { 100.0 } else { alike as f64 / ink as f64 * 100.0 };
    Ok(whole.min(drawn).clamp(0.0, 100.0).round() as u32)
}

/// The draft as the canvas would show it, on the page's ground colour.
async fn render_draft(app: &AppHandle, run: &CaptureRun) -> Result<Vec<u8>, String> {
    let doc = format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><style>{}html,body{{margin:0;overflow:hidden;background:{}}}</style></head><body>{}</body></html>",
        // The bundled families the draft names, so the score sees the type the canvas shows.
        crate::mcp::frame::font_faces_inline(app, std::path::Path::new(""), &run.html),
        if run.ground.is_empty() { "#fff" } else { &run.ground },
        run.html
    );
    render::render_html(app.clone(), doc, run.width.max(1.0), run.height.max(1.0), 1.0).await
}

/// Captures one component demo from the page at `url` (both themes when the page has a dark
/// switch), checks it against the canvas sanitiser and scores the draft against the original.
pub async fn capture(app: &AppHandle, url: &str, selector: Option<&str>, width: u32) -> Result<Captured, String> {
    let (light, dark, original_png, dark_png) = {
        let _guard = PREVIEW.lock().await;
        let w = open(app, url, width, 900).await?;
        let result = async {
            let first = capture_run(&w, selector, None).await?;
            let (light, dark, dark_png) = if first.has_dark {
                let light = capture_run(&w, selector, Some("light")).await?;
                let lp = shoot_element(&w, width, &light).await?;
                let dark = capture_run(&w, selector, Some("dark")).await?;
                let dp = shoot_element(&w, width, &dark).await?;
                ((light, Some(lp)), Some(dark), Some(dp))
            } else {
                let lp = shoot_element(&w, width, &first).await?;
                ((first, Some(lp)), None, None)
            };
            Ok::<_, String>((light.0, dark, light.1.unwrap_or_default(), dark_png))
        }
        .await;
        let _ = w.destroy();
        result?
    };
    let mut dropped = beryl_core::sanitize::parse(&light.html).dropped;
    if let Some(d) = &dark {
        dropped.extend(beryl_core::sanitize::parse(&d.html).dropped.into_iter().map(|x| format!("(dark) {x}")));
    }
    let result_png = render_draft(app, &light).await?;
    let similarity = similarity(&original_png, &result_png)?;
    let dark_similarity = match (&dark, &dark_png) {
        (Some(d), Some(p)) => Some(similarity_of(app, d, p).await?),
        _ => None,
    };
    Ok(Captured { light, dark, dropped, similarity, dark_similarity, original_png, result_png })
}

async fn similarity_of(app: &AppHandle, run: &CaptureRun, original: &[u8]) -> Result<u32, String> {
    similarity(original, &render_draft(app, run).await?)
}

/// Runs `script` (which returns JSON text) on the page at `url`, and pictures it (D-267).
pub async fn read(app: &AppHandle, url: &str, width: u32, height: u32, script: &str) -> Result<(serde_json::Value, Vec<u8>), String> {
    let _guard = PREVIEW.lock().await;
    let w = open(app, url, width, height).await?;
    let result = async {
        let v = json_str(&render::platform::eval_json(&w, script).await?)?;
        Ok::<_, String>((v, render::platform::capture(&w).await?))
    }
    .await;
    let _ = w.destroy();
    result
}

/// Opens `url` in a hidden window and captures it at each width (the first screen, or the whole
/// page up to 8000 px with `full`).
pub async fn preview(app: &AppHandle, url: &str, widths: &[u32], height: u32, full: bool) -> Result<Preview, String> {
    let _guard = PREVIEW.lock().await;
    let first = *widths.first().unwrap_or(&1440);
    let w = open(app, url, first, height).await?;
    let result = async {
        let mut shots = Vec::new();
        let mut title = String::new();
        for &width in widths {
            render::platform::prepare(&w, width as f64, height as f64, 1.0)?;
            tokio::time::sleep(Duration::from_millis(450)).await;
            let m = json_str(&render::platform::eval_json(&w, MEASURE).await?)?;
            title = m["title"].as_str().unwrap_or_default().to_owned();
            let page_h = m["height"].as_u64().unwrap_or(height as u64) as u32;
            let shot_h = if full { page_h.max(height) } else { height };
            if shot_h != height {
                render::platform::prepare(&w, width as f64, shot_h as f64, 1.0)?;
                tokio::time::sleep(Duration::from_millis(350)).await;
            }
            let png = render::platform::capture(&w).await?;
            if shot_h != height {
                render::platform::prepare(&w, width as f64, height as f64, 1.0)?;
            }
            shots.push(Shot {
                width,
                height: shot_h,
                overflow: m["overflow"].as_u64().unwrap_or(0) as u32,
                wide: m["wide"].as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect()).unwrap_or_default(),
                png,
            });
        }
        let errors = render::platform::eval_json(&w, "JSON.stringify(window.__berylErrors || [])").await.ok().and_then(|r| json_str(&r).ok()).and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default();
        Ok::<_, String>(Preview { url: url.to_owned(), title, errors, shots })
    }
    .await;
    let _ = w.destroy();
    result
}

/// Joins a path to the app's base URL.
pub fn at(base: &str, path: Option<&str>) -> Result<String, String> {
    let b = tauri::Url::parse(base).map_err(|e| e.to_string())?;
    match path.map(str::trim).filter(|p| !p.is_empty()) {
        None => Ok(b.to_string()),
        Some(p) if p.starts_with("http://") || p.starts_with("https://") => {
            let u = tauri::Url::parse(p).map_err(|e| e.to_string())?;
            if u.origin() != b.origin() {
                return Err(format!("{p} is not on the app ({base})"));
            }
            Ok(u.to_string())
        }
        Some(p) => b.join(p).map(|u| u.to_string()).map_err(|e| e.to_string()),
    }
}

// --- Commands --------------------------------------------------------------------------------

type Ws<'a> = tauri::State<'a, Arc<Workspace>>;

#[tauri::command]
#[specta::specta]
pub fn dev_status(ws: Ws<'_>, project: String) -> DevStatus {
    status(&ws, &project, 80)
}

#[tauri::command]
#[specta::specta]
pub async fn dev_start(ws: Ws<'_>, project: String) -> Result<DevStatus, String> {
    let ws: Arc<Workspace> = (*ws).clone();
    start(&ws, &project, Duration::from_secs(90), false).await
}

#[tauri::command]
#[specta::specta]
pub fn dev_stop(ws: Ws<'_>, project: String) -> DevStatus {
    stop(&project);
    status(&ws, &project, 80)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What capture.js writes for a spinner, a button with ::before and a token-coloured chart
    /// (the shapes e2e/capture.spec.ts checks) goes onto the canvas without losses.
    #[test]
    fn captured_html_is_canvas_ready() {
        let html = r#"<style>@keyframes spin { 100% { transform: rotate(360deg); } }</style><div style="padding-top: 24px; padding-right: 24px; padding-bottom: 24px; padding-left: 24px; font-family: Inter; font-size: 16px; color: rgb(17, 17, 17); background-color: rgb(255, 255, 255); border-top-left-radius: 12px; position: relative; width: 530px; box-sizing: border-box; font-variant-numeric: tabular-nums; mix-blend-mode: multiply; aspect-ratio: 16 / 9; backdrop-filter: blur(12px); filter: blur(1px); text-decoration-line: underline; list-style-type: none; overflow-x: hidden; overflow-y: hidden; grid-template-columns: 1fr 1fr; justify-items: center; z-index: 2; text-shadow: rgb(0, 0, 0) 0px 1px 2px; white-space: nowrap; letter-spacing: -0.2px; flex-basis: 50%; order: 1; align-content: center; object-fit: cover"><div style="width: 24px; height: 24px; border-top-width: 3px; border-top-style: solid; border-top-color: rgb(17, 17, 17); animation-name: spin; animation-duration: 0.8s; animation-timing-function: linear; animation-delay: 0s; animation-iteration-count: infinite; animation-direction: normal; animation-fill-mode: none; transform: matrix(1, 0, 0, 1, 0, 0); transform-origin: 12px 12px; box-sizing: border-box"></div><button data-b-name="btn 1" style="display: inline-flex; column-gap: 6px; outline-style: solid; outline-width: 2px; outline-color: rgb(37, 99, 235)"><span data-b-name="::before" style="color: rgb(125, 211, 252)">→</span>Continue</button><svg viewBox="0 0 100 50" width="300" height="150"><rect x="10" y="10" width="20" height="40" fill="var(--chart-1, rgb(37, 99, 235))"></rect><path d="M0 40 L50 10" stroke="var(--chart-2, rgb(1, 2, 3))" stroke-width="2px" fill="none" style="animation-name: spin; animation-duration: 1s; animation-timing-function: ease; animation-delay: 0s; animation-iteration-count: 1; animation-direction: normal; animation-fill-mode: none; transform-box: fill-box; transform-origin: center"></path></svg><img data-b-name="canvas drawing" alt="" src="data:image/png;base64,iVBORw0KGgo=" style="width: 200px; height: 100px"></div>"#;
        let p = beryl_core::sanitize::parse(html);
        assert!(p.dropped.is_empty(), "{:?}", p.dropped);
    }

    #[test]
    fn similarity_is_100_for_the_same_picture_and_low_for_another() {
        let png = |c: u8| {
            let img = image::RgbaImage::from_pixel(80, 40, image::Rgba([c, c, c, 255]));
            let mut b = std::io::Cursor::new(Vec::new());
            img.write_to(&mut b, image::ImageFormat::Png).unwrap();
            b.into_inner()
        };
        assert_eq!(similarity(&png(200), &png(200)).unwrap(), 100);
        assert!(similarity(&png(255), &png(0)).unwrap() < 10);
        assert!(similarity(&png(255), &png(250)).unwrap() > 85);
        // Half the drawing missing on a white ground is half, not 90.
        let bars = |both: bool| {
            let mut img = image::RgbaImage::from_pixel(400, 200, image::Rgba([255, 255, 255, 255]));
            for x in 40..360 {
                for y in (20..40).chain(if both { 150..170 } else { 0..0 }) {
                    img.put_pixel(x, y, image::Rgba([60, 60, 200, 255]));
                }
            }
            let mut b = std::io::Cursor::new(Vec::new());
            img.write_to(&mut b, image::ImageFormat::Png).unwrap();
            b.into_inner()
        };
        let half = similarity(&bars(true), &bars(false)).unwrap();
        assert!(half < 60, "{half}");
        assert_eq!(similarity(&bars(true), &bars(true)).unwrap(), 100);
    }

    #[test]
    fn finds_dev_urls() {
        assert_eq!(find_url("  \x1b[32m➜\x1b[39m  Local:   \x1b[36mhttp://localhost:\x1b[1m5173\x1b[22m/\x1b[39m").as_deref(), Some("http://localhost:5173/"));
        assert_eq!(find_url("- Local:        http://0.0.0.0:3000").as_deref(), Some("http://localhost:3000"));
        assert_eq!(find_url("ready started server on [::]:3000, url: http://localhost:3000.").as_deref(), Some("http://localhost:3000"));
        assert_eq!(find_url("see https://nextjs.org/docs"), None);
        assert_eq!(at("http://localhost:5173/", Some("/pricing")).unwrap(), "http://localhost:5173/pricing");
        assert!(at("http://localhost:5173/", Some("https://example.com/")).is_err());
        let toks = vec![("color-brand".to_owned(), "#0e7490".to_owned()), ("space".to_owned(), "16px".to_owned())];
        let (h, n) = tokenize_colors("<b style=\"color: rgb(14, 116, 144); background-color: rgba(14, 116, 144, 0.5); border-color: rgb(1, 2, 3)\">", &toks);
        assert_eq!(n, 1);
        assert!(h.contains("color: var(--color-brand);") && h.contains("rgba(14, 116, 144, 0.5)") && h.contains("rgb(1, 2, 3)"), "{h}");
    }
}
