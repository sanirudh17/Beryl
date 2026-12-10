// SPDX-License-Identifier: AGPL-3.0-only
//! Figma import and export, Copy for Figma, and `.pen`/`.sketch` readers (step 13, D-176–D-178).
//!
//! - Decode: vendored `open-pencil-fig` (MIT, credited in NOTICE) parses `.fig` archives and
//!   `(figmeta)`/`(figma)` clipboard buffers; `map.rs` translates them into editable Beryl
//!   frames, tokens, components and an honest per-node [`report::ImportReport`].
//! - Export: `encode.rs` writes self-describing `fig-kiwi` archives (`.fig`) and clipboard HTML
//!   (`Copy for Figma`) from `beryl_core::scene::Scene`.
//! - Peers: `pen.rs` reads pen.dev `.pen` JSON; `sketch.rs` reads `.sketch` zip archives.

pub mod encode;
mod kiwi_write;
pub mod map;
pub mod pen;
pub mod report;
pub mod sketch;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use base64::Engine as _;
use beryl_core::ops::{Entries, Op, OpsRequest};
use beryl_core::scene::SceneReport;
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{AppHandle, Manager};

use crate::documents::{LOCAL_USER, Workspace};
use crate::figma::report::{FontSwap, ImportReport, font_stack};

pub const DESIGN_FILE_EXTS: [&str; 3] = ["fig", "pen", "sketch"];

/// Batch outcome of `import_design_file` (one or more `.fig`, `.pen`, `.sketch` files).
#[derive(Debug, Clone, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DesignImportBatch {
    pub reports: Vec<ImportReport>,
    pub failed: Vec<String>,
    pub cancelled: bool,
}

/// Clipboard payload for Copy for Figma (`text/html` Kiwi buffer + editable SVG fallback).
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct FigmaClipboard {
    pub html: String,
    pub svg: String,
    pub frames: u32,
    pub report: SceneReport,
}

fn ws(app: &AppHandle) -> Arc<Workspace> {
    app.state::<Arc<Workspace>>().inner().clone()
}

fn project_dir(app: &AppHandle, project: &str) -> Result<PathBuf, String> {
    ws(app).with(project, |p| Ok(PathBuf::from(p.info().path)))
}

fn filename_of(path: &str) -> String {
    Path::new(path)
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("Design")
        .to_owned()
}

/// Detects format from filename extension or magic bytes.
fn detect_format(name: &str, bytes: &[u8]) -> &'static str {
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".pen") {
        return "pen";
    }
    if lower.ends_with(".sketch") {
        return "sketch";
    }
    if lower.ends_with(".fig") {
        return "fig";
    }
    if bytes.starts_with(b"fig-kiwi") || bytes.starts_with(b"fig-jam.") || bytes.starts_with(b"fig-deck") {
        return "fig";
    }
    if bytes.starts_with(b"PK\x03\x04") {
        // Distinguish zipped `.fig` (contains `canvas.fig`) vs `.sketch` (contains `document.json`).
        if let Ok(mut z) = zip::ZipArchive::new(std::io::Cursor::new(bytes)) {
            if z.by_name("document.json").is_ok() {
                return "sketch";
            }
            if z.by_name("canvas.fig").is_ok() {
                return "fig";
            }
        }
    }
    if bytes.iter().find(|b| !b.is_ascii_whitespace()) == Some(&b'{') {
        return "pen";
    }
    "fig"
}

/// Imports design bytes (`.fig`, `.pen`, `.sketch`, or `figma-clipboard`) into `project`/`page`,
/// stores the report, and notifies views when tokens changed.
pub fn import_bytes_into(
    app: &AppHandle,
    project: &str,
    page: &str,
    source: &str,
    bytes: &[u8],
    format_override: Option<&str>,
    origin: &str,
) -> Result<ImportReport, String> {
    let dir = project_dir(app, project)?;
    let fmt = format_override.unwrap_or_else(|| detect_format(source, bytes));
    let mut rep = ws(app).with(project, |p| {
        let r = match fmt {
            "pen" => pen::import_pen_bytes(p, &dir, page, bytes, source, origin),
            "sketch" => sketch::import_sketch_bytes(p, &dir, page, bytes, source, origin),
            "figma-clipboard" => map::import_fig_bytes(p, &dir, page, bytes, source, "figma-clipboard", origin),
            _ => map::import_fig_bytes(p, &dir, page, bytes, source, "fig", origin),
        };
        r.map_err(beryl_core::project::ProjectError::Invalid)
    })?;
    rep.project = project.to_owned();
    rep.page = page.to_owned();
    let saved = report::save_report(rep);
    if saved.tokens_imported > 0 {
        crate::design::changed(app, project, "tokens");
    }
    Ok(saved)
}

/// Imports Figma clipboard HTML (`(figmeta)` + `(figma)`) into `project`/`page`.
pub fn import_clipboard_into(
    app: &AppHandle,
    project: &str,
    page: &str,
    html: &str,
    origin: &str,
) -> Result<ImportReport, String> {
    let payload = map::parse_clipboard_html(html)?;
    let source = if payload.file_key.is_empty() {
        "Figma clipboard".to_owned()
    } else {
        format!("Figma clipboard ({})", payload.file_key)
    };
    import_bytes_into(app, project, page, &source, &payload.bytes, Some("figma-clipboard"), origin)
}

/// Exports frames to a `.fig` archive (called from `export::run` for `Format::Fig`).
pub async fn export_fig(
    app: &AppHandle,
    project: &str,
    page: &str,
    frames: &[(String, String)],
) -> Result<(Vec<u8>, SceneReport), String> {
    let mut scenes = Vec::with_capacity(frames.len());
    let mut report = SceneReport::default();
    for (id, name) in frames {
        let sc = crate::export::scene_for(app, project, page, id, true).await?;
        let rep = sc.report();
        report.vector += rep.vector;
        report.rasterized.extend(rep.rasterized);
        report.truncated |= rep.truncated;
        scenes.push((name.clone(), sc));
    }
    // Figma needs a thumbnail; the first frame at 400px wide, or a plain one when it will not render.
    let thumbnail = match frames.first() {
        Some((id, _)) => crate::export::picture(app, project, page, id, crate::export::Format::Png, None, Some(400.0), None, false).await.ok(),
        None => None,
    };
    let bytes = encode::encode_fig_archive(&scenes, thumbnail)?;
    Ok((bytes, report))
}

/// Builds a Copy for Figma clipboard payload (`text/html` + SVG fallback) for `frames`.
pub async fn copy_for_figma_data(
    app: &AppHandle,
    project: &str,
    page: &str,
    frame_ids: &[String],
) -> Result<FigmaClipboard, String> {
    let frames: Vec<(String, String)> = ws(app).with(project, |p| {
        let pg = p.page(page)?;
        let ids: Vec<String> = if frame_ids.is_empty() { pg.frames() } else { frame_ids.to_vec() };
        let mut out = Vec::new();
        for id in ids {
            // Allow copying either a frame or a layer inside a frame (resolving to its frame).
            let mut cur = id.clone();
            let mut found = None;
            for _ in 0..64 {
                let Some(n) = pg.node(&cur) else { break };
                if n.frame.is_some() {
                    found = Some((cur.clone(), n.name.unwrap_or_else(|| "Frame".into())));
                    break;
                }
                match n.parent {
                    Some(parent) => cur = parent,
                    None => break,
                }
            }
            if let Some(pair) = found
                && !out.iter().any(|(fid, _)| fid == &pair.0)
            {
                out.push(pair);
            }
        }
        Ok(out)
    })?;
    if frames.is_empty() {
        return Err("select a frame to copy for Figma".into());
    }
    let mut scenes = Vec::with_capacity(frames.len());
    let mut report = SceneReport::default();
    for (id, name) in &frames {
        let sc = crate::export::scene_for(app, project, page, id, true).await?;
        let rep = sc.report();
        report.vector += rep.vector;
        report.rasterized.extend(rep.rasterized);
        report.truncated |= rep.truncated;
        scenes.push((name.clone(), sc));
    }
    let html = encode::encode_figma_clipboard(&scenes);
    let (svg, _) = crate::export::svg(app, project, page, &frames[0].0).await.unwrap_or_else(|_| (String::new(), SceneReport::default()));
    Ok(FigmaClipboard {
        html,
        svg,
        frames: frames.len() as u32,
        report,
    })
}

/// Applies font swaps from the missing-font dialog in one undoable batch per affected frame.
pub fn apply_swaps(
    app: &AppHandle,
    project: &str,
    page: &str,
    report_id: &str,
    swaps: &[FontSwap],
    origin: &str,
) -> Result<ImportReport, String> {
    let mut rep = report::get_report(report_id)
        .ok_or_else(|| format!("no import report {report_id}"))?;
    if swaps.is_empty() {
        return Ok(rep);
    }

    let swap_map: HashMap<String, String> = swaps
        .iter()
        .filter(|s| !s.from.trim().is_empty() && !s.to.trim().is_empty())
        .map(|s| (s.from.trim().to_ascii_lowercase(), s.to.trim().to_owned()))
        .collect();
    if swap_map.is_empty() {
        return Ok(rep);
    }

    // Group ops by frame so each frame gets one clean atomic undoable batch.
    let mut by_frame: HashMap<String, Vec<Op>> = HashMap::new();
    ws(app).with(project, |p| {
        let pg = p.page(page)?;
        for mf in &rep.missing_fonts {
            let Some(target_family) = swap_map.get(&mf.family.to_ascii_lowercase()) else {
                continue;
            };
            let stack = font_stack(target_family);
            for nid in &mf.node_ids {
                let mut cur = nid.clone();
                let mut frame_id = None;
                for _ in 0..64 {
                    let Some(n) = pg.node(&cur) else { break };
                    if n.frame.is_some() {
                        frame_id = Some(cur);
                        break;
                    }
                    match n.parent {
                        Some(parent) => cur = parent,
                        None => break,
                    }
                }
                if let Some(fid) = frame_id {
                    by_frame.entry(fid).or_default().push(Op::SetStyles {
                        id: nid.clone(),
                        styles: Entries(vec![("font-family".into(), Some(stack.clone()))]),
                    });
                }
            }
        }
        for (fid, ops) in by_frame {
            if !ops.is_empty() {
                let _ = p.apply_ops(
                    page,
                    &OpsRequest { frame: fid, rev: None, ops, mutation_id: None },
                    origin,
                )?;
            }
        }
        Ok(())
    })?;

    rep.missing_fonts
        .retain(|mf| !swap_map.contains_key(&mf.family.to_ascii_lowercase()));
    Ok(report::save_report(rep))
}

// ---------- Tauri commands ----------

/// Imports one or more `.fig`, `.pen`, or `.sketch` files into the page. Opens a file picker if
/// `paths` is omitted.
#[tauri::command]
#[specta::specta]
pub async fn import_design_file(
    app: AppHandle,
    project: String,
    page: String,
    paths: Option<Vec<String>>,
) -> Result<DesignImportBatch, String> {
    let paths = match paths {
        Some(p) => p,
        None => {
            use tauri_plugin_dialog::DialogExt;
            let a = app.clone();
            let picked = tauri::async_runtime::spawn_blocking(move || {
                a.dialog()
                    .file()
                    .set_title("Import Figma, .pen or .sketch")
                    .add_filter("Design files (.fig, .pen, .sketch)", &DESIGN_FILE_EXTS)
                    .blocking_pick_files()
            })
            .await
            .map_err(|e| e.to_string())?;
            match picked {
                Some(list) => list
                    .into_iter()
                    .filter_map(|p| p.into_path().ok())
                    .map(|p| p.to_string_lossy().into_owned())
                    .collect(),
                None => return Ok(DesignImportBatch { cancelled: true, ..Default::default() }),
            }
        }
    };

    let mut out = DesignImportBatch::default();
    for path in paths {
        let name = filename_of(&path);
        match std::fs::read(&path) {
            Ok(bytes) => match import_bytes_into(&app, &project, &page, &name, &bytes, None, LOCAL_USER) {
                Ok(rep) => out.reports.push(rep),
                Err(e) => out.failed.push(format!("{name}: {e}")),
            },
            Err(e) => out.failed.push(format!("{name}: {e}")),
        }
    }
    Ok(out)
}

/// Imports a dropped `.fig`, `.pen`, or `.sketch` file sent as base64 from the webview.
#[tauri::command]
#[specta::specta]
pub async fn import_design_bytes(
    app: AppHandle,
    project: String,
    page: String,
    name: String,
    data: String,
) -> Result<ImportReport, String> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data.trim())
        .map_err(|e| format!("invalid base64 data: {e}"))?;
    import_bytes_into(&app, &project, &page, &name, &bytes, None, LOCAL_USER)
}

/// Imports Figma's `(figmeta)`/`(figma)` clipboard HTML directly onto the current page.
#[tauri::command]
#[specta::specta]
pub async fn import_figma_clipboard(
    app: AppHandle,
    project: String,
    page: String,
    html: String,
) -> Result<ImportReport, String> {
    import_clipboard_into(&app, &project, &page, &html, LOCAL_USER)
}

/// Fetches a stored import report by id, or the latest report for a project.
#[tauri::command]
#[specta::specta]
pub fn get_import_report(id: Option<String>, project: Option<String>) -> Option<ImportReport> {
    match id {
        Some(id) if !id.trim().is_empty() => report::get_report(id.trim()),
        _ => report::latest_report(project.as_deref()),
    }
}

/// Swaps missing font families from an import report to available Beryl fonts.
#[tauri::command]
#[specta::specta]
pub async fn apply_font_swaps(
    app: AppHandle,
    project: String,
    page: String,
    report_id: String,
    swaps: Vec<FontSwap>,
) -> Result<ImportReport, String> {
    apply_swaps(&app, &project, &page, &report_id, &swaps, LOCAL_USER)
}

/// Builds Figma clipboard HTML + SVG fallback for the given frames (or all frames on the page).
#[tauri::command]
#[specta::specta]
pub async fn copy_for_figma(
    app: AppHandle,
    project: String,
    page: String,
    frames: Vec<String>,
) -> Result<FigmaClipboard, String> {
    copy_for_figma_data(&app, &project, &page, &frames).await
}
