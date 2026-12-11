// SPDX-License-Identifier: AGPL-3.0-only
//! Library fonts (D-200) in projects: the font picker's Library group, and copying a family into
//! a project the first time a design uses it, so the project (and its exports) carry the files.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use base64::Engine;
use tauri::{AppHandle, Emitter, Manager};

use super::{Kind, Library};
use crate::mcp::assets::ProjectFont;

/// One installed face: its file in the library, weight and style.
pub struct LibFace {
    pub path: PathBuf,
    pub weight: String,
    pub style: String,
}

pub struct LibFont {
    pub family: String,
    pub license: String,
    pub faces: Vec<LibFace>,
}

pub fn fonts(lib: &Library) -> Vec<LibFont> {
    lib.of_kind(Kind::Font)
        .into_iter()
        .filter_map(|it| {
            let faces: Vec<LibFace> = it.detail["faces"]
                .as_array()?
                .iter()
                .filter_map(|f| {
                    Some(LibFace {
                        path: lib.file(Kind::Font, f["file"].as_str()?)?,
                        weight: f["weight"].as_str().unwrap_or("400").to_owned(),
                        style: f["style"].as_str().unwrap_or("normal").to_owned(),
                    })
                })
                .filter(|f| f.path.exists())
                .collect();
            let family = it.detail["family"].as_str().unwrap_or(&it.name).to_owned();
            (!faces.is_empty()).then_some(LibFont { family, license: it.license, faces })
        })
        .collect()
}

/// Copies a library family into the project's fonts. Returns how many faces were copied (none
/// when the project already has the family).
pub fn copy_to_project(lib: &Library, project_dir: &Path, family: &str) -> Result<usize, String> {
    let f = fonts(lib).into_iter().find(|f| f.family.eq_ignore_ascii_case(family.trim())).ok_or_else(|| format!("no font {family} in the library"))?;
    if crate::mcp::assets::project_font_families(project_dir).contains(&f.family.to_lowercase()) {
        return Ok(0);
    }
    let mut n = 0;
    for face in &f.faces {
        let r = crate::mcp::assets::upload_font(project_dir, &face.path.to_string_lossy(), &f.family, &f.license, Some(&face.weight), Some(&face.style))?;
        if let Some(e) = r.get("error").and_then(|e| e.as_str()) {
            return Err(e.to_owned());
        }
        n += 1;
    }
    Ok(n)
}

/// Library families named in `text` (a tool call's arguments) that the project lacks, copied in.
/// Returns the families copied.
pub fn copy_used(lib: &Library, project_dir: &Path, text: &str) -> Vec<String> {
    let lower = text.to_lowercase();
    let have = crate::mcp::assets::project_font_families(project_dir);
    let mut out = Vec::new();
    for f in fonts(lib) {
        let fam = f.family.to_lowercase();
        if have.contains(&fam) || !named_in(&lower, &fam) {
            continue;
        }
        if copy_to_project(lib, project_dir, &f.family).is_ok_and(|n| n > 0) {
            out.push(f.family);
        }
    }
    out
}

/// Whether `family` (lowercase) is named as a font in `text` (lowercase): within 80 characters
/// after `font` (font-family, the font shorthand, fontFamily) with no `;`, brace or tag between.
fn named_in(text: &str, family: &str) -> bool {
    let mut from = 0;
    while let Some(i) = text[from..].find(family) {
        let at = from + i;
        let before_ok = text[..at].chars().next_back().is_none_or(|c| !c.is_alphanumeric());
        let after_ok = text[at + family.len()..].chars().next().is_none_or(|c| !c.is_alphanumeric());
        if before_ok && after_ok {
            let start = at.saturating_sub(80);
            let start = (start..=at).find(|k| text.is_char_boundary(*k)).unwrap_or(at);
            if let Some(f) = text[start..at].rfind("font") {
                if !text[start + f..at].contains([';', '{', '}', '<', '>']) {
                    return true;
                }
            }
        }
        from = at + family.len();
    }
    false
}

/// After an agent's write: library fonts the arguments name are copied into the project.
pub fn after_write(app: &AppHandle, project: &str, args: &serde_json::Value) {
    let Some(lib) = super::global() else { return };
    if lib.of_kind(Kind::Font).is_empty() {
        return;
    }
    let ws = app.state::<Arc<crate::documents::Workspace>>();
    let Ok(dir) = ws.with(project, |p| Ok(PathBuf::from(p.info().path))) else { return };
    let copied = copy_used(&lib, &dir, &args.to_string());
    if !copied.is_empty() {
        tracing::info!(?copied, project, "library fonts copied into the project");
        let _ = app.emit_to("main", "project-fonts-changed", serde_json::json!({ "project": project }));
    }
}

/// The library's fonts for the font picker, as data URLs.
#[tauri::command]
#[specta::specta]
pub fn library_fonts(app: AppHandle) -> Vec<ProjectFont> {
    let lib = Library::of(&app);
    let mut out = Vec::new();
    for f in fonts(&lib) {
        for face in f.faces {
            let Ok(bytes) = std::fs::read(&face.path) else { continue };
            let mime = match face.path.extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase().as_str() {
                "woff2" => "font/woff2",
                "woff" => "font/woff",
                "otf" => "font/otf",
                _ => "font/ttf",
            };
            out.push(ProjectFont {
                family: f.family.clone(),
                weight: face.weight,
                style: face.style,
                license: f.license.clone(),
                filename: face.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
                data_url: format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(&bytes)),
            });
        }
    }
    out
}

/// Copies a library family into the project (the font picker's choice of a Library font).
#[tauri::command]
#[specta::specta]
pub fn library_font_to_project(app: AppHandle, project: String, family: String) -> Result<u32, String> {
    let ws = app.state::<Arc<crate::documents::Workspace>>();
    let dir = ws.with(&project, |p| Ok(PathBuf::from(p.info().path)))?;
    let n = copy_to_project(&Library::of(&app), &dir, &family)?;
    if n > 0 {
        let _ = app.emit_to("main", "project-fonts-changed", serde_json::json!({ "project": project }));
    }
    Ok(n as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::install::{Req, install};
    use crate::library::source::Tree;

    #[test]
    fn a_used_library_font_is_copied_into_the_project_once() {
        let d = tempfile::tempdir().unwrap();
        let lib = Library::at(d.path().join("library"));
        let ttf = crate::library::fontname::test_ttf("Brand Grotesk", "Regular", 400, false);
        let t = Tree {
            label: "https://github.com/x/brand".into(),
            files: [("fonts/BrandGrotesk-Regular.ttf".to_owned(), ttf), ("OFL.txt".to_owned(), b"SIL Open Font License, Version 1.1".to_vec())].into_iter().collect(),
            ..Tree::default()
        };
        install(&lib, Some(&t), Req::new(Kind::Font, "https://github.com/x/brand")).unwrap();
        let project = d.path().join("project");
        std::fs::create_dir_all(&project).unwrap();
        assert!(copy_used(&lib, &project, r#"{"html":"<h1 style=\"font-family: Inter\">Brand grotesk is lovely</h1>"}"#).is_empty(), "prose is not a font");
        let copied = copy_used(&lib, &project, r#"{"html":"<h1 style=\"font-family: 'Brand Grotesk', sans-serif\">Hi</h1>"}"#);
        assert_eq!(copied, vec!["Brand Grotesk".to_owned()]);
        assert!(crate::mcp::assets::project_font_families(&project).contains("brand grotesk"));
        assert!(copy_used(&lib, &project, "font-family: Brand Grotesk").is_empty(), "only once");
        assert!(named_in("font: 600 14px/1.2 brand grotesk, sans-serif", "brand grotesk"));
        assert!(named_in(r#"\"fontfamily\":\"brand grotesk\""#, "brand grotesk"));
    }
}
