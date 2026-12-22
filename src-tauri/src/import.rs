// SPDX-License-Identifier: AGPL-3.0-only
//! Import (step 13, D-174): pictures and SVG from files, pastes and drops, and web pages.
//! Pictures become project assets (`beryl-asset:`), SVG stays editable markup after the
//! sanitizer, and a web page is read in the hidden preview window into editable layers
//! (`devserver::pull`, D-170). The front end places the result through the ordinary edit path,
//! so every import can be undone.

use std::path::PathBuf;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::documents::Workspace;
use crate::mcp::assets;

/// One imported picture or SVG.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Imported {
    /// The layer's name: the file's name without its extension.
    pub name: String,
    /// `beryl-asset:<file>` for a picture; empty for SVG.
    pub url: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    /// Sanitized SVG markup, inserted as editable layers.
    pub svg: Option<String>,
    /// What the sanitizer removed, if anything.
    pub dropped: Vec<String>,
}

/// The result of importing several files: what came in and what could not.
#[derive(Debug, Clone, Default, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ImportBatch {
    pub items: Vec<Imported>,
    pub failed: Vec<String>,
    /// The user closed the file picker.
    pub cancelled: bool,
}

/// A web page read into layers.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct WebImport {
    pub html: String,
    pub width: f64,
    pub height: f64,
    pub title: String,
    pub url: String,
    pub images: u32,
    pub colors_as_tokens: u32,
    pub notes: Vec<String>,
}

pub const IMAGE_EXTS: [&str; 7] = ["png", "jpg", "jpeg", "webp", "gif", "avif", "svg"];

fn ws(app: &AppHandle) -> Arc<Workspace> {
    app.state::<Arc<Workspace>>().inner().clone()
}

fn project_dir(app: &AppHandle, project: &str) -> Result<PathBuf, String> {
    ws(app).with(project, |p| Ok(PathBuf::from(p.info().path)))
}

fn stem(name: &str) -> String {
    let file = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let s = file.rsplit_once('.').map(|(a, _)| a).unwrap_or(file);
    if s.trim().is_empty() { "Image".into() } else { s.to_owned() }
}

/// Turns `import_asset`'s answer into an [`Imported`], reading SVG markup back for inline use.
fn imported(dir: &std::path::Path, name: &str, v: serde_json::Value) -> Result<Imported, String> {
    let filename = v["filename"].as_str().unwrap_or_default().to_owned();
    let dropped = v["dropped"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect()).unwrap_or_default();
    let is_svg = filename.ends_with(".svg");
    let svg = if is_svg { Some(std::fs::read_to_string(dir.join("assets").join(&filename)).map_err(|e| e.to_string())?) } else { None };
    Ok(Imported {
        name: stem(name),
        url: if is_svg { String::new() } else { format!("beryl-asset:{filename}") },
        width: v["width"].as_u64().map(|x| x as u32),
        height: v["height"].as_u64().map(|x| x as u32),
        svg,
        dropped,
    })
}

/// Imports picture and SVG files into the project. Without `paths`, asks for them.
#[tauri::command]
#[specta::specta]
pub async fn import_images(app: AppHandle, project: String, paths: Option<Vec<String>>) -> Result<ImportBatch, String> {
    let dir = project_dir(&app, &project)?;
    let paths = match paths {
        Some(p) => p,
        None => {
            use tauri_plugin_dialog::DialogExt;
            let a = app.clone();
            let picked = tauri::async_runtime::spawn_blocking(move || {
                a.dialog().file().set_title("Import images").add_filter("Images and SVG", &IMAGE_EXTS).blocking_pick_files()
            })
            .await
            .map_err(|e| e.to_string())?;
            match picked {
                Some(list) => list.into_iter().filter_map(|p| p.into_path().ok()).map(|p| p.to_string_lossy().into_owned()).collect(),
                None => return Ok(ImportBatch { cancelled: true, ..Default::default() }),
            }
        }
    };
    tauri::async_runtime::spawn_blocking(move || {
        let mut out = ImportBatch::default();
        for p in paths {
            match assets::import_asset(&dir, &p, None, None, None).and_then(|v| imported(&dir, &p, v)) {
                Ok(i) => out.items.push(i),
                Err(e) => out.failed.push(format!("{}: {e}", stem(&p))),
            }
        }
        out
    })
    .await
    .map_err(|e| e.to_string())
}

/// Imports a pasted or dropped picture held in memory (base64: far lighter over IPC than a
/// JSON array of numbers).
#[tauri::command]
#[specta::specta]
pub async fn import_image_data(app: AppHandle, project: String, name: String, mime: Option<String>, data: String) -> Result<Imported, String> {
    use base64::Engine;
    let bytes = base64::engine::general_purpose::STANDARD.decode(data.trim()).map_err(|e| format!("not base64: {e}"))?;
    let dir = project_dir(&app, &project)?;
    tauri::async_runtime::spawn_blocking(move || {
        let v = assets::import_asset_bytes(&dir, bytes, mime.as_deref(), "pasted", None, None, Some(&stem(&name)))?;
        imported(&dir, &name, v)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Swaps colours that match the project's tokens, as every web import does.
fn with_tokens(app: &AppHandle, project: &str, html: &str) -> Result<(String, u32), String> {
    let tokens: Vec<(String, String)> = ws(app)
        .with(project, |pr| Ok(pr.tokens()))?
        .into_iter()
        .filter(|t| t.kind == beryl_core::design::TokenKind::Color)
        .map(|t| (t.name, t.light))
        .collect();
    let (html, n) = crate::devserver::tokenize_colors(html, &tokens);
    Ok((html, n as u32))
}

/// What the Chrome extension puts before a page's markup (D-253).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct PageHead {
    title: String,
    url: String,
    width: f64,
    height: f64,
    images: u32,
    notes: Vec<String>,
}

impl Default for PageHead {
    fn default() -> Self {
        PageHead { title: String::new(), url: String::new(), width: 1440.0, height: 900.0, images: 0, notes: vec![] }
    }
}

const PAGE_MARK: &str = "<!--beryl-page ";
const MAX_PAGE: usize = 96 * 1024 * 1024;

fn captured(text: &str) -> Result<(PageHead, &str), String> {
    if text.len() > MAX_PAGE {
        return Err("that page is too large to paste".into());
    }
    let (json, html) = text.trim_start().strip_prefix(PAGE_MARK).and_then(|r| r.split_once("-->")).ok_or("that is not a page copied by the Beryl extension")?;
    let mut head: PageHead = serde_json::from_str(json).map_err(|e| format!("the copied page could not be read: {e}"))?;
    head.width = head.width.clamp(1.0, 8000.0);
    head.height = head.height.clamp(1.0, 60000.0);
    head.title = head.title.chars().take(120).collect();
    Ok((head, html.trim()))
}

/// A page copied by the Chrome extension, ready to place. Its markup goes through the sanitizer
/// when it is placed, like any other paste.
#[tauri::command]
#[specta::specta]
pub async fn import_captured_page(app: AppHandle, project: String, text: String) -> Result<WebImport, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (h, html) = captured(&text)?;
        let (html, colors_as_tokens) = with_tokens(&app, &project, html)?;
        Ok(WebImport { html, width: h.width, height: h.height, title: h.title, url: h.url, images: h.images, colors_as_tokens, notes: h.notes })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Shows the Chrome extension's folder, to load in Chrome, and returns its path.
#[tauri::command]
#[specta::specta]
pub fn extension_folder(app: AppHandle) -> Result<String, String> {
    let dir = app.path().resource_dir().map_err(|e| e.to_string())?.join("extension");
    if !dir.join("manifest.json").exists() {
        return Err("the extension is missing from this copy of Beryl".into());
    }
    let shown = dir.to_string_lossy().trim_start_matches(r"\\?\").to_owned();
    #[cfg(windows)]
    std::process::Command::new("explorer").arg(&shown).spawn().map_err(|e| e.to_string())?;
    Ok(shown)
}

/// Reads a web page at `width` into editable HTML (the user asked for it in the Import menu).
pub async fn read_webpage(app: &AppHandle, project: &str, url: &str, selector: Option<&str>, width: u32) -> Result<WebImport, String> {
    let url = url.trim();
    let url = if assets::is_http_url(url) { url.to_owned() } else { format!("https://{url}") };
    if tauri::Url::parse(&url).map(|u| u.host_str().is_none()).unwrap_or(true) {
        return Err("that is not a web address".into());
    }
    if !app.state::<Arc<crate::AppState>>().online_assets() {
        return Err("online features are off (Settings, Privacy)".into());
    }
    let selector = selector.filter(|s| !s.trim().is_empty()).unwrap_or("body");
    let p = crate::devserver::pull(app, &url, selector, width.clamp(240, 2560)).await?;
    let (html, colors_as_tokens) = with_tokens(app, project, &p.html)?;
    Ok(WebImport { html, width: p.width, height: p.height, title: p.title, url, images: p.images, colors_as_tokens, notes: p.notes })
}

#[tauri::command]
#[specta::specta]
pub async fn import_webpage(app: AppHandle, project: String, url: String, width: Option<u32>) -> Result<WebImport, String> {
    read_webpage(&app, &project, &url, None, width.unwrap_or(1440)).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copied_page_reads_back() {
        let (h, html) = captured("<!--beryl-page {\"title\":\"Shop\",\"url\":\"https://x.test/\",\"width\":1280,\"height\":99999999,\"images\":2}-->\r\n<div>Hi</div>\r\n").unwrap();
        assert_eq!((h.title.as_str(), h.width, h.height, h.images, html), ("Shop", 1280.0, 60000.0, 2, "<div>Hi</div>"));
        assert!(captured("<div>Hi</div>").is_err());
    }

    #[test]
    fn names_come_from_the_file() {
        assert_eq!(stem(r"C:\pics\Hero shot.final.png"), "Hero shot.final");
        assert_eq!(stem("logo.svg"), "logo");
        assert_eq!(stem(".png"), "Image");
    }

    #[test]
    fn svg_comes_back_as_markup_and_pictures_as_assets() {
        let dir = std::env::temp_dir().join(format!("beryl-import-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" onload="x()"><circle cx="12" cy="12" r="10" fill="red"/></svg>"#;
        let v = assets::import_asset_bytes(&dir, svg.to_vec(), Some("image/svg+xml"), "test", None, None, Some("dot")).unwrap();
        let i = imported(&dir, "dot.svg", v).unwrap();
        let markup = i.svg.unwrap();
        assert!(markup.contains("<circle") && !markup.contains("onload"), "{markup}");
        assert!(i.url.is_empty());

        let mut png = Vec::new();
        image::DynamicImage::new_rgba8(3, 2).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let v = assets::import_asset_bytes(&dir, png, None, "test", None, None, Some("px")).unwrap();
        let i = imported(&dir, "px.png", v).unwrap();
        assert!(i.url.starts_with("beryl-asset:px-"), "{}", i.url);
        assert_eq!((i.width, i.height), (Some(3), Some(2)));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
