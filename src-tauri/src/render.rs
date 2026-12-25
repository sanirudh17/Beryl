// SPDX-License-Identifier: AGPL-3.0-only
//! Render requests: a frame to pixels, off screen.
//!
//! One hidden window (`render`) loads `render.html`, which holds the design in a sandboxed iframe
//! with no scripts. No capability names that window, so it cannot call Beryl's commands. The
//! caller hands over a self-contained static document (fonts and images inline); WebView2's
//! `CapturePreview` returns a PNG.
//!
//! Up to three render windows work side by side (D-223), so agents editing frames in parallel
//! do not wait in one line for screenshots and layout checks. Each window holds one render at a
//! time; the first is used whenever it is free, so a lone agent keeps one warm window, and the
//! others open only under load and close again when idle.

use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

/// The largest side we render, in device pixels (WebView2 surfaces stop well above this).
const MAX_SIDE: f64 = 8192.0;
/// The most render windows at once; `BERYL_RENDER_SLOTS` (1 to 4) sets fewer or more.
const MAX_SLOTS: usize = 4;

/// How many render windows may work at once.
fn slots() -> usize {
    static N: std::sync::LazyLock<usize> = std::sync::LazyLock::new(|| {
        std::env::var("BERYL_RENDER_SLOTS").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(3usize).clamp(1, MAX_SLOTS)
    });
    *N
}

static FREE: std::sync::LazyLock<tokio::sync::Semaphore> = std::sync::LazyLock::new(|| tokio::sync::Semaphore::new(slots()));
static LOCKS: [tokio::sync::Mutex<()>; MAX_SLOTS] = [const { tokio::sync::Mutex::const_new(()) }; MAX_SLOTS];
/// Bumped by every render in a slot; the idle closer checks it did not move.
static GENERATION: [std::sync::atomic::AtomicU64; MAX_SLOTS] = [const { std::sync::atomic::AtomicU64::new(0) }; MAX_SLOTS];

/// Every render window's label starts with this.
pub const LABEL: &str = "render";
fn label(slot: usize) -> String {
    if slot == 0 { LABEL.into() } else { format!("{LABEL}-{slot}") }
}
/// With no render for this long the window closes: its renderer process (about 90 MB) and its
/// last surface (up to 8192 px a side) are freed. An agent's next screenshot opens it again in
/// about a second (D-212; was 90 s).
const IDLE_CLOSE: Duration = Duration::from_secs(20);

fn close_when_idle(app: &AppHandle, slot: usize) {
    use std::sync::atomic::Ordering;
    let generation = GENERATION[slot].fetch_add(1, Ordering::SeqCst) + 1;
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(IDLE_CLOSE).await;
        // A later render restarts the wait; one still running holds the lock.
        if GENERATION[slot].load(Ordering::SeqCst) != generation {
            return;
        }
        let Ok(_held) = LOCKS[slot].try_lock() else { return };
        if GENERATION[slot].load(Ordering::SeqCst) != generation {
            return;
        }
        if let Some(w) = app.get_webview_window(&label(slot)) {
            let _ = w.destroy();
        }
    });
}

/// Takes a free render slot, the lowest first (it is the one most likely to be open already).
async fn take_slot() -> Result<(tokio::sync::SemaphorePermit<'static>, usize, tokio::sync::MutexGuard<'static, ()>), String> {
    let permit = FREE.acquire().await.map_err(|e| e.to_string())?;
    loop {
        for (i, lock) in LOCKS.iter().enumerate().take(slots()) {
            if let Ok(guard) = lock.try_lock() {
                return Ok((permit, i, guard));
            }
        }
        // A permit means a slot is free; the idle closer may hold its lock for a moment.
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

fn window(app: &AppHandle, slot: usize) -> Result<tauri::WebviewWindow, String> {
    let label = label(slot);
    if let Some(w) = app.get_webview_window(&label) {
        return Ok(w);
    }
    WebviewWindowBuilder::new(app, &label, WebviewUrl::App("render.html".into()))
        .additional_browser_args(crate::BROWSER_ARGS)
        .title("Beryl render")
        .visible(false)
        .skip_taskbar(true)
        .decorations(false)
        .focused(false)
        .inner_size(400.0, 300.0)
        .build()
        .map_err(|e| e.to_string())
}

/// A document loaded into the render window. Holding it keeps the window for this caller; the
/// next render waits until it is dropped.
pub struct Loaded {
    _guard: tokio::sync::MutexGuard<'static, ()>,
    _permit: tokio::sync::SemaphorePermit<'static>,
    w: tauri::WebviewWindow,
}

impl Loaded {
    /// Keeps the GPU process busy for the next few seconds, so the capture after this is not left
    /// waiting for it to wake (see `render.html`, D-223).
    fn wake(&self) {
        let _ = self.w.eval("window.__wake?.()");
    }

    /// The loaded document as a PNG.
    pub async fn capture(&self) -> Result<Vec<u8>, String> {
        let t0 = Instant::now();
        self.wake();
        let png = platform::capture(&self.w).await;
        tracing::debug!(capture = t0.elapsed().as_millis() as u64, "render captured");
        png
    }

    /// Captures only the box `x, y, w, h` (CSS pixels) at `scale`, without resizing the surface:
    /// Chromium paints just that area at the higher scale. Much faster than a rescale for a small
    /// layer in a large frame.
    pub async fn capture_clip(&self, x: f64, y: f64, w: f64, h: f64, scale: f64) -> Result<Vec<u8>, String> {
        use base64::Engine as _;
        let t0 = Instant::now();
        self.wake();
        let params = serde_json::json!({
            "format": "png",
            "fromSurface": true,
            "captureBeyondViewport": true,
            "clip": {"x": x, "y": y, "width": w, "height": h, "scale": scale},
        });
        let out = platform::devtools(&self.w, "Page.captureScreenshot", &params.to_string()).await?;
        let v: serde_json::Value = serde_json::from_str(&out).map_err(|e| e.to_string())?;
        let data = v["data"].as_str().ok_or("no image in the capture")?;
        tracing::debug!(capture = t0.elapsed().as_millis() as u64, "render clip captured");
        base64::engine::general_purpose::STANDARD.decode(data).map_err(|e| e.to_string())
    }

    /// Re-rasterises the loaded document at another scale without loading it again: layout is in
    /// CSS pixels, so boxes read at one scale still hold. Waits two frames for the repaint.
    pub async fn rescale(&self, width: f64, height: f64, scale: f64) -> Result<f64, String> {
        let scale = scale.clamp(0.1, 4.0).min(MAX_SIDE / width.max(height));
        platform::prepare(&self.w, width, height, scale)?;
        self.w
            .eval("window.__painted = false; requestAnimationFrame(() => requestAnimationFrame(() => { window.__painted = true }))")
            .map_err(|e| e.to_string())?;
        wait_until(&self.w, "window.__painted === true", Duration::from_secs(5)).await?;
        Ok(scale)
    }

    /// Waits until `cond` (a script) is true in the render page, for up to 5 s.
    pub async fn until(&self, cond: &str) -> Result<(), String> {
        wait_until(&self.w, cond, Duration::from_secs(5)).await
    }

    /// Waits until the page has painted twice (after a script changed what it shows).
    pub async fn painted(&self) -> Result<(), String> {
        self.w
            .eval("window.__painted = false; requestAnimationFrame(() => requestAnimationFrame(() => { window.__painted = true }))")
            .map_err(|e| e.to_string())?;
        wait_until(&self.w, "window.__painted === true", Duration::from_secs(5)).await
    }

    /// Evaluates a script in the render page (it reaches the design through `window.__doc()`) and
    /// returns its JSON result.
    pub async fn eval(&self, expr: &str) -> Result<serde_json::Value, String> {
        let raw = platform::eval_json(&self.w, expr).await?;
        serde_json::from_str(&raw).map_err(|e| e.to_string())
    }
}

/// Loads a static, self-contained HTML document at `width`×`height` CSS pixels and `scale` device
/// pixels per CSS pixel, and waits until its fonts and images are in.
pub async fn load(app: &AppHandle, html: &str, width: f64, height: f64, scale: f64) -> Result<Loaded, String> {
    if !(width >= 1.0 && height >= 1.0) {
        return Err("nothing to render: the frame has no size".into());
    }
    let scale = scale.clamp(0.1, 4.0).min(MAX_SIDE / width.max(height));
    let t0 = Instant::now();
    let (permit, slot, guard) = take_slot().await?;
    let queued = t0.elapsed();
    close_when_idle(app, slot);
    let w = window(app, slot)?;
    wait_until(&w, "document.readyState === 'complete' && typeof window.__render === 'function'", Duration::from_secs(10))
        .await?;
    let opened = t0.elapsed();
    platform::prepare(&w, width, height, scale)?;
    let sized = t0.elapsed();
    let call = format!(
        "window.__render({}, {}, {})",
        serde_json::to_string(html).map_err(|e| e.to_string())?,
        width,
        height
    );
    w.eval(&call).map_err(|e| e.to_string())?;
    wait_until(&w, "window.__ready === true", Duration::from_secs(15)).await?;
    // RUST_LOG=beryl_lib::render=debug: where a render's time goes (D-223).
    tracing::debug!(
        slot,
        queued = queued.as_millis() as u64,
        open = (opened - queued).as_millis() as u64,
        size = (sized - opened).as_millis() as u64,
        load = (t0.elapsed() - sized).as_millis() as u64,
        "render loaded"
    );
    Ok(Loaded { _guard: guard, _permit: permit, w })
}

/// Renders a static HTML document to PNG bytes (see [`load`]).
#[tauri::command]
#[specta::specta]
pub async fn render_html(app: AppHandle, html: String, width: f64, height: f64, scale: f64) -> Result<Vec<u8>, String> {
    if scale < 1.0 {
        // A surface smaller than the window minimum is cropped, not shrunk: lay the page out at
        // 1× and let DevTools scale the picture down (thumbnails, small previews).
        let l = load(&app, &html, width, height, 1.0).await?;
        return l.capture_clip(0.0, 0.0, width, height, scale.max(0.02)).await;
    }
    load(&app, &html, width, height, scale).await?.capture().await
}

async fn wait_until(w: &tauri::WebviewWindow, expr: &str, limit: Duration) -> Result<(), String> {
    let start = Instant::now();
    let check = format!("!!({expr})");
    loop {
        if platform::eval_json(w, &check).await? == "true" {
            return Ok(());
        }
        if start.elapsed() > limit {
            return Err("the render window did not finish in time".into());
        }
        tokio::time::sleep(Duration::from_millis(16)).await;
    }
}

#[cfg(windows)]
pub(crate) mod platform {
    use tauri::async_runtime::channel;
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2Controller2, ICoreWebView2Controller3, COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG, COREWEBVIEW2_COLOR,
    };
    use webview2_com::{CallDevToolsProtocolMethodCompletedHandler, CapturePreviewCompletedHandler, ExecuteScriptCompletedHandler};
    use windows062::core::{Interface, HSTRING};
    use windows062::Win32::Foundation::RECT;
    use windows062::Win32::System::Com::{IStream, STATFLAG_NONAME, STREAM_SEEK_SET};
    use windows062::Win32::UI::Shell::SHCreateMemStream;

    /// Asks WebView2 to hold as little memory as it can (`low`), or to work normally: low drops
    /// caches and GPU tiles while nobody is looking (D-212).
    pub fn set_memory_low(w: &tauri::WebviewWindow, low: bool) {
        use webview2_com::Microsoft::Web::WebView2::Win32::{
            ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
        };
        let _ = w.with_webview(move |pw| {
            let level = if low { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW } else { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL };
            unsafe {
                if let Ok(core) = pw.controller().CoreWebView2()
                    && let Ok(c19) = core.cast::<ICoreWebView2_19>()
                {
                    let _ = c19.SetMemoryUsageTargetLevel(level);
                }
            }
        });
    }

    /// Sizes the hidden surface: CSS size × scale in device pixels, at a fixed rasterization
    /// scale, so the result never depends on the monitor.
    pub fn prepare(w: &tauri::WebviewWindow, width: f64, height: f64, scale: f64) -> Result<(), String> {
        let pw = (width * scale).round() as i32;
        let ph = (height * scale).round() as i32;
        w.set_size(tauri::PhysicalSize::new(pw as u32, ph as u32)).map_err(|e| e.to_string())?;
        let (tx, rx) = std::sync::mpsc::channel();
        w.with_webview(move |pw_| {
            let r = (|| -> windows062::core::Result<()> {
                let c = pw_.controller();
                unsafe {
                    if let Ok(c3) = c.cast::<ICoreWebView2Controller3>() {
                        c3.SetShouldDetectMonitorScaleChanges(false)?;
                        c3.SetRasterizationScale(scale)?;
                    }
                    // A transparent ground: what the design leaves empty stays empty in the PNG
                    // (a rounded icon exports as its shape, with no white corners to trim).
                    if let Ok(c2) = c.cast::<ICoreWebView2Controller2>() {
                        c2.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR { A: 0, R: 255, G: 255, B: 255 })?;
                    }
                    c.SetBounds(RECT { left: 0, top: 0, right: pw, bottom: ph })?;
                    // A hidden window still paints when its controller says it is visible.
                    c.SetIsVisible(true)?;
                }
                Ok(())
            })();
            let _ = tx.send(r.map_err(|e| e.to_string()));
        })
        .map_err(|e| e.to_string())?;
        rx.recv().map_err(|e| e.to_string())?
    }

    /// Runs a script and returns its result as JSON text (WebView2 serialises it).
    pub async fn eval_json(w: &tauri::WebviewWindow, expr: &str) -> Result<String, String> {
        let (tx, mut rx) = channel::<Result<String, String>>(1);
        let script = HSTRING::from(expr);
        w.with_webview(move |pw| {
            let tx2 = tx.clone();
            let r = (|| -> windows062::core::Result<()> {
                let core = unsafe { pw.controller().CoreWebView2()? };
                let handler = ExecuteScriptCompletedHandler::create(Box::new(move |res, out: String| {
                    let _ = tx2.try_send(res.map(|_| out).map_err(|e| e.to_string()));
                    Ok(())
                }));
                unsafe { core.ExecuteScript(&script, &handler) }
            })();
            if let Err(e) = r {
                let _ = tx.try_send(Err(e.to_string()));
            }
        })
        .map_err(|e| e.to_string())?;
        rx.recv().await.unwrap_or_else(|| Err("render window closed".into()))
    }

    /// Calls a DevTools protocol method on the window's page and returns its JSON result.
    pub async fn devtools(w: &tauri::WebviewWindow, method: &str, params: &str) -> Result<String, String> {
        let (tx, mut rx) = channel::<Result<String, String>>(1);
        let name = method.to_owned();
        let method = HSTRING::from(method);
        let params = HSTRING::from(params);
        let t0 = std::time::Instant::now();
        w.with_webview(move |pw| {
            let tx2 = tx.clone();
            let started = t0.elapsed();
            let r = (|| -> windows062::core::Result<()> {
                let core = unsafe { pw.controller().CoreWebView2()? };
                let handler = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |res, out: String| {
                    tracing::debug!(method = %name, dispatch = started.as_millis() as u64, done = t0.elapsed().as_millis() as u64, "devtools call");
                    let _ = tx2.try_send(res.map(|_| out).map_err(|e| e.to_string()));
                    Ok(())
                }));
                unsafe { core.CallDevToolsProtocolMethod(&method, &params, &handler) }
            })();
            if let Err(e) = r {
                let _ = tx.try_send(Err(e.to_string()));
            }
        })
        .map_err(|e| e.to_string())?;
        rx.recv().await.unwrap_or_else(|| Err("window closed".into()))
    }

    pub async fn capture(w: &tauri::WebviewWindow) -> Result<Vec<u8>, String> {
        let (tx, mut rx) = channel::<Result<Vec<u8>, String>>(1);
        w.with_webview(move |pw| {
            let tx2 = tx.clone();
            let r = (|| -> windows062::core::Result<()> {
                let core = unsafe { pw.controller().CoreWebView2()? };
                let stream: IStream = unsafe { SHCreateMemStream(None) }.ok_or_else(windows062::core::Error::empty)?;
                let s2 = stream.clone();
                let handler = CapturePreviewCompletedHandler::create(Box::new(move |res| {
                    let out = res.map_err(|e| e.to_string()).and_then(|_| read_all(&s2));
                    let _ = tx2.try_send(out);
                    Ok(())
                }));
                unsafe { core.CapturePreview(COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG, &stream, &handler) }
            })();
            if let Err(e) = r {
                let _ = tx.try_send(Err(e.to_string()));
            }
        })
        .map_err(|e| e.to_string())?;
        rx.recv().await.unwrap_or_else(|| Err("render window closed".into()))
    }

    fn read_all(s: &IStream) -> Result<Vec<u8>, String> {
        unsafe {
            let mut stat = Default::default();
            s.Stat(&mut stat, STATFLAG_NONAME).map_err(|e| e.to_string())?;
            s.Seek(0, STREAM_SEEK_SET, None).map_err(|e| e.to_string())?;
            let mut buf = vec![0u8; stat.cbSize as usize];
            let mut read = 0u32;
            s.Read(buf.as_mut_ptr().cast(), buf.len() as u32, Some(&mut read)).ok().map_err(|e| e.to_string())?;
            buf.truncate(read as usize);
            Ok(buf)
        }
    }
}

#[cfg(not(windows))]
pub(crate) mod platform {
    pub fn prepare(_: &tauri::WebviewWindow, _: f64, _: f64, _: f64) -> Result<(), String> {
        Err("rendering is only available on Windows for now".into())
    }
    pub async fn eval_json(_: &tauri::WebviewWindow, _: &str) -> Result<String, String> {
        Err("rendering is only available on Windows for now".into())
    }
    pub async fn capture(_: &tauri::WebviewWindow) -> Result<Vec<u8>, String> {
        Err("rendering is only available on Windows for now".into())
    }
    pub async fn devtools(_: &tauri::WebviewWindow, _: &str, _: &str) -> Result<String, String> {
        Err("rendering is only available on Windows for now".into())
    }
}
