// SPDX-License-Identifier: AGPL-3.0-only
//! Sketch (`.sketch`) reader into editable Beryl frames, colour tokens and an honest
//! [`ImportReport`] (BUILD §11, D-178; follows OpenPencil's `packages/sketch` MIT reference,
//! credited in NOTICE).

use std::collections::{BTreeMap, HashMap};
use std::io::Read;
use std::path::Path;
use std::time::Instant;

use beryl_core::design::{Token, TokenKind};
use beryl_core::model::FrameBox;
use beryl_core::ops::{Entries, Op, OpsRequest, Position};
use beryl_core::project::Project;
use serde_json::Value;

use crate::figma::report::{
    ImportNodeReport, ImportReport, ImportStatus, MissingFont, font_stack, is_available_font,
    suggest_font_swap,
};
use crate::mcp::assets;

struct SketchCtx<'a> {
    project_dir: &'a Path,
    files: HashMap<String, Vec<u8>>,
    imported_images: HashMap<String, String>,
    project_fonts: &'a [String],
    missing_fonts: BTreeMap<String, Vec<String>>,
    reports: Vec<ImportNodeReport>,
    warnings: Vec<String>,
    id_counter: u32,
    id_prefix: String,
}

impl<'a> SketchCtx<'a> {
    fn next_id(&mut self) -> String {
        self.id_counter += 1;
        format!("s{}{:04x}", &self.id_prefix[..3], self.id_counter & 0xffff)
    }

    fn record_font(&mut self, family: &str, node_id: &str) {
        let clean = family.trim();
        if clean.is_empty() || is_available_font(clean, self.project_fonts) {
            return;
        }
        let list = self.missing_fonts.entry(clean.to_owned()).or_default();
        if !list.iter().any(|x| x == node_id) {
            list.push(node_id.to_owned());
        }
    }

    fn import_image_ref(&mut self, img_ref: &str, name: &str) -> Option<String> {
        if let Some(cached) = self.imported_images.get(img_ref) {
            return Some(cached.clone());
        }
        let raw = self.files.get(img_ref)?.clone();
        let v = assets::import_asset_bytes(
            self.project_dir,
            raw,
            None,
            "sketch-import",
            Some("user-provided"),
            None,
            Some(name),
        )
        .ok()?;
        let url = v["url"].as_str()?.to_owned();
        self.imported_images.insert(img_ref.to_owned(), url.clone());
        Some(url)
    }
}

/// Imports a `.sketch` zip archive into `project` on `page_id`.
pub fn import_sketch_bytes(
    project: &mut Project,
    project_dir: &Path,
    page_id: &str,
    bytes: &[u8],
    source: &str,
    origin: &str,
) -> Result<ImportReport, String> {
    let started = Instant::now();
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes))
        .map_err(|e| format!("not a valid .sketch archive: {e}"))?;

    let mut files: HashMap<String, Vec<u8>> = HashMap::new();
    for i in 0..archive.len() {
        let Ok(mut entry) = archive.by_index(i) else { continue };
        if entry.is_dir() {
            continue;
        }
        let Ok(name) = entry.name().map(|s| s.into_owned()) else {
            continue;
        };
        let mut buf = Vec::new();
        if entry.read_to_end(&mut buf).is_ok() {
            files.insert(name, buf);
        }
    }

    let meta: Value = files
        .get("meta.json")
        .and_then(|b| serde_json::from_slice(b).ok())
        .unwrap_or_default();
    let version = meta["version"].as_u64().unwrap_or(0);
    let doc: Value = files
        .get("document.json")
        .and_then(|b| serde_json::from_slice(b).ok())
        .ok_or_else(|| "sketch archive is missing document.json".to_owned())?;

    // Import shared colour swatches into Beryl tokens.
    let mut tokens = Vec::new();
    if let Some(swatches) = doc["sharedSwatches"]["objects"].as_array() {
        for sw in swatches {
            let name = sw["name"].as_str().unwrap_or_default();
            let slug = slugify(name);
            if slug.is_empty() {
                continue;
            }
            if let Some(col) = sketch_color(&sw["value"]) {
                tokens.push(Token {
                    name: slug,
                    kind: TokenKind::Color,
                    light: col,
                    group: Some("sketch".into()),
                    ..Default::default()
                });
            }
        }
    }
    let mut warnings = Vec::new();
    let mut tokens_imported = 0u32;
    for t in tokens {
        match project.put_token(t, None, origin) {
            Ok(_) => tokens_imported += 1,
            Err(e) => warnings.push(format!("skipped Sketch swatch: {e}")),
        }
    }

    let page_refs: Vec<String> = doc["pages"]
        .as_array()
        .map(|a| a.iter().filter_map(|p| p["_ref"].as_str().map(|r| format!("{r}.json"))).collect())
        .unwrap_or_default();
    if page_refs.is_empty() {
        return Err("sketch archive has no pages".into());
    }

    let first_page: Value = page_refs
        .iter()
        .find_map(|p| files.get(p).or_else(|| files.get(p.trim_end_matches(".json"))))
        .and_then(|b| serde_json::from_slice(b).ok())
        .ok_or_else(|| "could not read Sketch page JSON".to_owned())?;

    let project_fonts = read_project_fonts(project_dir);
    let prefix = format!("{:08x}", rand::random::<u32>());
    let mut ctx = SketchCtx {
        project_dir,
        files,
        imported_images: HashMap::new(),
        project_fonts: &project_fonts,
        missing_fonts: BTreeMap::new(),
        reports: Vec::new(),
        warnings,
        id_counter: 0,
        id_prefix: prefix,
    };

    let mut next_x = next_frame_x(project, page_id);
    let mut frame_ids = Vec::new();
    let mut components_imported = 0u32;

    if let Some(layers) = first_page["layers"].as_array() {
        for layer in layers {
            if layer["isVisible"].as_bool() == Some(false) {
                continue;
            }
            let cls = layer["_class"].as_str().unwrap_or("");
            let name = layer["name"].as_str().filter(|s| !s.is_empty()).unwrap_or("Artboard");
            let w = layer["frame"]["width"].as_f64().unwrap_or(800.0).max(1.0);
            let h = layer["frame"]["height"].as_f64().unwrap_or(600.0).max(1.0);
            let fbox = FrameBox { x: next_x, y: 80.0, w: w.round(), h: h.round() };
            next_x += w.round() + 120.0;

            let Ok(fid) = project.create_frame(page_id, origin, Some(name), fbox) else {
                continue;
            };
            if cls == "symbolMaster" {
                components_imported += 1;
            }

            let mut styles = vec![
                ("box-sizing".into(), Some("border-box".into())),
                ("position".into(), Some("relative".into())),
                ("overflow".into(), Some("hidden".into())),
            ];
            let mut approx = Vec::new();
            if layer["hasBackgroundColor"].as_bool() == Some(true)
                && let Some(bg) = sketch_color(&layer["backgroundColor"])
            {
                styles.push(("background-color".into(), Some(bg)));
            }
            apply_sketch_style(&layer["style"], &mut styles, &mut approx, &mut ctx);

            let mut html = String::new();
            if let Some(kids) = layer["layers"].as_array() {
                for kid in kids {
                    emit_sketch_layer(kid, &mut html, &mut ctx, 0);
                }
            }

            ctx.reports.push(ImportNodeReport {
                node_id: fid.clone(),
                source_id: layer["do_objectID"].as_str().unwrap_or_default().to_owned(),
                name: name.to_owned(),
                kind: cls.to_owned(),
                status: if approx.is_empty() { ImportStatus::Exact } else { ImportStatus::Approximated },
                reason: approx.join("; "),
                fixed: false,
            });

            let mut ops = vec![Op::SetStyles { id: fid.clone(), styles: Entries(styles) }];
            if !html.trim().is_empty() {
                ops.push(Op::InsertHtml { parent: fid.clone(), html, position: Position::Last });
            }
            if let Err(e) = project.apply_ops(
                page_id,
                &OpsRequest { frame: fid.clone(), rev: None, ops, mutation_id: None },
                origin,
            ) {
                ctx.warnings.push(format!("artboard \"{name}\": {e}"));
            }
            frame_ids.push(fid);
        }
    }

    let (mut exact, mut approximated, mut rasterized, mut failed) = (0u32, 0u32, 0u32, 0u32);
    for r in &ctx.reports {
        match r.status {
            ImportStatus::Exact => exact += 1,
            ImportStatus::Approximated => approximated += 1,
            ImportStatus::Rasterized => rasterized += 1,
            ImportStatus::Failed => failed += 1,
        }
    }
    let missing_fonts: Vec<MissingFont> = ctx
        .missing_fonts
        .into_iter()
        .map(|(family, node_ids)| MissingFont {
            suggested_swap: suggest_font_swap(&family).to_owned(),
            count: node_ids.len() as u32,
            family,
            node_ids,
        })
        .collect();

    Ok(ImportReport {
        id: format!("imp-{}", ctx.id_prefix),
        project: project.info().id,
        page: page_id.to_owned(),
        source: source.to_owned(),
        format: "sketch".into(),
        schema_version: format!("sketch v{version}"),
        elapsed_ms: started.elapsed().as_millis().min(u32::MAX as u128) as u32,
        frame_ids,
        tokens_imported,
        components_imported,
        exact,
        approximated,
        rasterized,
        failed,
        nodes: ctx.reports,
        missing_fonts,
        warnings: ctx.warnings,
    })
}

fn emit_sketch_layer(layer: &Value, out: &mut String, ctx: &mut SketchCtx<'_>, depth: u32) {
    if depth > 48 || layer["isVisible"].as_bool() == Some(false) {
        return;
    }
    let cls = layer["_class"].as_str().unwrap_or("");
    if cls == "slice" {
        return;
    }
    let src_id = layer["do_objectID"].as_str().unwrap_or_default();
    let name = layer["name"].as_str().filter(|s| !s.is_empty()).unwrap_or(cls);
    let node_id = ctx.next_id();

    let x = layer["frame"]["x"].as_f64().unwrap_or(0.0);
    let y = layer["frame"]["y"].as_f64().unwrap_or(0.0);
    let w = layer["frame"]["width"].as_f64().unwrap_or(0.0);
    let h = layer["frame"]["height"].as_f64().unwrap_or(0.0);

    let mut styles = vec![
        ("box-sizing".into(), Some("border-box".into())),
        ("position".into(), Some("absolute".into())),
        ("left".into(), Some(format!("{x}px"))),
        ("top".into(), Some(format!("{y}px"))),
    ];
    if w > 0.0 {
        styles.push(("width".into(), Some(format!("{w}px"))));
    }
    if h > 0.0 {
        styles.push(("height".into(), Some(format!("{h}px"))));
    }
    let mut approx = Vec::new();

    if cls == "text" {
        styles.push(("margin".into(), Some("0".into())));
        styles.push(("white-space".into(), Some("pre-wrap".into())));
        let text = layer["attributedString"]["string"].as_str().unwrap_or("");
        if let Some(first_attr) = layer["attributedString"]["attributes"].as_array().and_then(|a| a.first()) {
            let a = &first_attr["attributes"];
            if let Some(font) = a["MSAttributedStringFontAttribute"]["attributes"].as_object() {
                if let Some(fnm) = font.get("name").and_then(Value::as_str) {
                    let family = fnm.split('-').next().unwrap_or(fnm);
                    ctx.record_font(family, &node_id);
                    styles.push(("font-family".into(), Some(font_stack(family))));
                    if fnm.to_ascii_lowercase().contains("bold") {
                        styles.push(("font-weight".into(), Some("700".into())));
                    } else if fnm.to_ascii_lowercase().contains("semibold") {
                        styles.push(("font-weight".into(), Some("600".into())));
                    } else if fnm.to_ascii_lowercase().contains("medium") {
                        styles.push(("font-weight".into(), Some("500".into())));
                    }
                }
                if let Some(sz) = font.get("size").and_then(Value::as_f64) {
                    styles.push(("font-size".into(), Some(format!("{sz}px"))));
                }
            }
            if let Some(col) = sketch_color(&a["MSAttributedStringColorAttribute"]) {
                styles.push(("color".into(), Some(col)));
            }
        }
        out.push_str(&format!(
            "<p data-b-id=\"{node_id}\" data-b-name=\"{}\" style=\"{}\">{}</p>",
            esc_attr(name),
            esc_attr(&join_styles(&styles)),
            esc_text(text),
        ));
        ctx.reports.push(ImportNodeReport {
            node_id,
            source_id: src_id.to_owned(),
            name: name.to_owned(),
            kind: "text".into(),
            status: ImportStatus::Exact,
            reason: String::new(),
            fixed: false,
        });
        return;
    }

    if cls == "bitmap" {
        if let Some(img_ref) = layer["image"]["_ref"].as_str()
            && let Some(url) = ctx.import_image_ref(img_ref, name)
        {
            styles.push(("object-fit".into(), Some("cover".into())));
            out.push_str(&format!(
                "<img data-b-id=\"{node_id}\" data-b-name=\"{}\" src=\"{}\" alt=\"{}\" style=\"{}\"/>",
                esc_attr(name),
                esc_attr(&url),
                esc_attr(name),
                esc_attr(&join_styles(&styles)),
            ));
            ctx.reports.push(ImportNodeReport {
                node_id,
                source_id: src_id.to_owned(),
                name: name.to_owned(),
                kind: "bitmap".into(),
                status: ImportStatus::Exact,
                reason: String::new(),
                fixed: false,
            });
            return;
        }
        approx.push("bitmap image ref not found in archive".into());
    }

    if cls == "oval" {
        styles.push(("border-radius".into(), Some("9999px".into())));
    } else if let Some(r) = layer["fixedRadius"].as_f64().filter(|r| *r > 0.0) {
        styles.push(("border-radius".into(), Some(format!("{r}px"))));
    }
    apply_sketch_style(&layer["style"], &mut styles, &mut approx, ctx);

    ctx.reports.push(ImportNodeReport {
        node_id: node_id.clone(),
        source_id: src_id.to_owned(),
        name: name.to_owned(),
        kind: cls.to_owned(),
        status: if approx.is_empty() { ImportStatus::Exact } else { ImportStatus::Approximated },
        reason: approx.join("; "),
        fixed: false,
    });

    out.push_str(&format!(
        "<div data-b-id=\"{node_id}\" data-b-name=\"{}\" style=\"{}\">",
        esc_attr(name),
        esc_attr(&join_styles(&styles)),
    ));
    if let Some(kids) = layer["layers"].as_array() {
        for kid in kids {
            emit_sketch_layer(kid, out, ctx, depth + 1);
        }
    }
    out.push_str("</div>");
}

fn apply_sketch_style(
    style: &Value,
    styles: &mut Vec<(String, Option<String>)>,
    approx: &mut Vec<String>,
    ctx: &mut SketchCtx<'_>,
) {
    if let Some(op) = style["contextSettings"]["opacity"].as_f64()
        && (op - 1.0).abs() > 1e-3
    {
        styles.push(("opacity".into(), Some(format!("{op:.3}"))));
    }
    if let Some(fills) = style["fills"].as_array() {
        for f in fills.iter().rev() {
            if f["isEnabled"].as_bool() == Some(false) {
                continue;
            }
            match f["fillType"].as_u64().unwrap_or(0) {
                0 => {
                    if let Some(c) = sketch_color(&f["color"]) {
                        styles.push(("background-color".into(), Some(c)));
                        break;
                    }
                }
                1 => {
                    if let Some(stops) = f["gradient"]["stops"].as_array() {
                        let s: Vec<String> = stops
                            .iter()
                            .filter_map(|st| {
                                let c = sketch_color(&st["color"])?;
                                let p = st["position"].as_f64().unwrap_or(0.0) * 100.0;
                                Some(format!("{c} {p:.1}%"))
                            })
                            .collect();
                        if !s.is_empty() {
                            styles.push(("background".into(), Some(format!("linear-gradient(180deg, {})", s.join(", ")))));
                            break;
                        }
                    }
                }
                4 => {
                    if let Some(img_ref) = f["image"]["_ref"].as_str()
                        && let Some(url) = ctx.import_image_ref(img_ref, "fill")
                    {
                        styles.push(("background".into(), Some(format!("url(\"{url}\") center/cover no-repeat"))));
                        break;
                    }
                    approx.push("image fill not embedded".into());
                }
                _ => {}
            }
        }
    }
    if let Some(borders) = style["borders"].as_array()
        && let Some(b) = borders.iter().find(|b| b["isEnabled"].as_bool() != Some(false))
        && let Some(c) = sketch_color(&b["color"])
    {
        let th = b["thickness"].as_f64().unwrap_or(1.0);
        if th > 0.0 {
            styles.push(("border".into(), Some(format!("{th}px solid {c}"))));
        }
    }
    let mut shadows = Vec::new();
    for (key, inset) in [("shadows", ""), ("innerShadows", "inset ")] {
        if let Some(arr) = style[key].as_array() {
            for sh in arr {
                if sh["isEnabled"].as_bool() == Some(false) {
                    continue;
                }
                let x = sh["offsetX"].as_f64().unwrap_or(0.0);
                let y = sh["offsetY"].as_f64().unwrap_or(0.0);
                let b = sh["blurRadius"].as_f64().unwrap_or(0.0);
                let sp = sh["spread"].as_f64().unwrap_or(0.0);
                if let Some(c) = sketch_color(&sh["color"]) {
                    shadows.push(format!("{inset}{x}px {y}px {b}px {sp}px {c}"));
                }
            }
        }
    }
    if !shadows.is_empty() {
        styles.push(("box-shadow".into(), Some(shadows.join(", "))));
    }
    if style["blur"]["isEnabled"].as_bool() == Some(true)
        && let Some(r) = style["blur"]["radius"].as_f64().filter(|r| *r > 0.0)
    {
        if style["blur"]["type"].as_u64() == Some(3) {
            styles.push(("backdrop-filter".into(), Some(format!("blur({r}px)"))));
        } else {
            styles.push(("filter".into(), Some(format!("blur({r}px)"))));
        }
    }
}

fn sketch_color(v: &Value) -> Option<String> {
    let r = (v["red"].as_f64()?.clamp(0.0, 1.0) * 255.0).round() as u8;
    let g = (v["green"].as_f64()?.clamp(0.0, 1.0) * 255.0).round() as u8;
    let b = (v["blue"].as_f64()?.clamp(0.0, 1.0) * 255.0).round() as u8;
    let a = v["alpha"].as_f64().unwrap_or(1.0).clamp(0.0, 1.0);
    if a >= 0.999 {
        Some(format!("#{r:02x}{g:02x}{b:02x}"))
    } else {
        Some(format!("rgba({r}, {g}, {b}, {a:.3})"))
    }
}

fn slugify(s: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = true;
    for c in s.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash {
            out.push('-');
            prev_dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    out
}

fn next_frame_x(project: &mut Project, page_id: &str) -> f64 {
    let Ok(pg) = project.page(page_id) else {
        return 80.0;
    };
    pg.frames()
        .iter()
        .filter_map(|id| pg.node(id).and_then(|n| n.frame).map(|f| f.x + f.w))
        .fold(None::<f64>, |a, r| Some(a.map_or(r, |x| x.max(r))))
        .map_or(80.0, |m| m + 120.0)
}

fn read_project_fonts(project_dir: &Path) -> Vec<String> {
    let Ok(raw) = std::fs::read_to_string(project_dir.join("assets").join("manifest.json")) else {
        return Vec::new();
    };
    let Ok(val) = serde_json::from_str::<Value>(&raw) else {
        return Vec::new();
    };
    val["items"]
        .as_array()
        .map(|a| a.iter().filter(|x| x["kind"] == "font").filter_map(|x| x["family"].as_str().map(str::to_owned)).collect())
        .unwrap_or_default()
}

fn join_styles(styles: &[(String, Option<String>)]) -> String {
    styles.iter().filter_map(|(k, v)| v.as_ref().map(|v| format!("{k}: {v}"))).collect::<Vec<_>>().join("; ")
}

fn esc_attr(s: &str) -> String {
    s.replace('&', "&amp;").replace('"', "&quot;").replace('<', "&lt;").replace('>', "&gt;")
}

fn esc_text(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('\r', "").replace('\n', "<br>")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn imports_sketch_archive_with_artboard_text_and_swatches() {
        let mut cur = std::io::Cursor::new(Vec::new());
        {
            let mut zw = zip::ZipWriter::new(&mut cur);
            let opts = zip::write::SimpleFileOptions::default();
            zw.start_file("meta.json", opts).unwrap();
            zw.write_all(br#"{"version":144,"appVersion":"99.5"}"#).unwrap();
            zw.start_file("document.json", opts).unwrap();
            zw.write_all(br#"{
              "pages":[{"_ref":"pages/p1"}],
              "sharedSwatches":{"objects":[{"name":"Brand Blue","value":{"red":0.125,"green":0.408,"blue":0.796,"alpha":1}}]}
            }"#).unwrap();
            zw.start_file("pages/p1.json", opts).unwrap();
            zw.write_all(br#"{
              "name":"Page 1",
              "layers":[{
                "_class":"artboard",
                "do_objectID":"A1",
                "name":"Hero",
                "isVisible":true,
                "hasBackgroundColor":true,
                "backgroundColor":{"red":1,"green":1,"blue":1,"alpha":1},
                "frame":{"x":0,"y":0,"width":480,"height":320},
                "layers":[{
                  "_class":"text",
                  "do_objectID":"T1",
                  "name":"Title",
                  "isVisible":true,
                  "frame":{"x":24,"y":24,"width":200,"height":32},
                  "attributedString":{
                    "string":"Sketch Ready",
                    "attributes":[{"location":0,"length":12,"attributes":{
                      "MSAttributedStringFontAttribute":{"attributes":{"name":"HelveticaNeue-Bold","size":22}},
                      "MSAttributedStringColorAttribute":{"red":0.07,"green":0.08,"blue":0.09,"alpha":1}
                    }}]
                  }
                }]
              }]
            }"#).unwrap();
            zw.finish().unwrap();
        }
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("Sk.beryl");
        let mut project = Project::create(&dir, "Sk").unwrap();
        let page = project.pages()[0].id.clone();

        let rep = import_sketch_bytes(&mut project, &dir, &page, &cur.into_inner(), "hero.sketch", "user:local").unwrap();
        assert_eq!(rep.frame_ids.len(), 1);
        assert_eq!(rep.tokens_imported, 1);
        assert_eq!(rep.failed, 0);
        assert_eq!(rep.missing_fonts.len(), 1);
        assert_eq!(rep.missing_fonts[0].family, "HelveticaNeue");
    }
}
