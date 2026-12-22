// SPDX-License-Identifier: AGPL-3.0-only
//! pen.dev (`.pen`) reader into editable Beryl frames, tokens and an honest [`ImportReport`]
//! (BUILD §11, D-178; follows OpenPencil's `packages/pen` MIT reference, credited in NOTICE).

use std::collections::{BTreeMap, HashMap};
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

struct PenCtx<'a> {
    project_fonts: &'a [String],
    vars: HashMap<String, String>,
    components: HashMap<String, Value>,
    missing_fonts: BTreeMap<String, Vec<String>>,
    reports: Vec<ImportNodeReport>,
    warnings: Vec<String>,
    id_counter: u32,
    id_prefix: String,
}

impl<'a> PenCtx<'a> {
    fn next_id(&mut self) -> String {
        self.id_counter += 1;
        format!("p{}{:04x}", &self.id_prefix[..3], self.id_counter & 0xffff)
    }

    fn resolve_str(&self, v: &Value) -> Option<String> {
        let s = v.as_str()?;
        if let Some(var) = s.strip_prefix('$') {
            if let Some(found) = self.vars.get(var) {
                return Some(found.clone());
            }
            let name = var.strip_prefix("--").unwrap_or(var);
            return Some(format!("var(--{name})"));
        }
        Some(s.to_owned())
    }

    fn resolve_num(&self, v: &Value) -> Option<f64> {
        if let Some(n) = v.as_f64() {
            return Some(n);
        }
        if let Some(s) = v.as_str()
            && let Some(var) = s.strip_prefix('$')
            && let Some(found) = self.vars.get(var)
        {
            return found.trim_end_matches("px").parse::<f64>().ok();
        }
        None
    }

    fn record_font(&mut self, family: &str, node_id: &str) {
        let clean = family.trim().trim_matches(['"', '\'']);
        if clean.is_empty() || clean.starts_with("var(") || is_available_font(clean, self.project_fonts) {
            return;
        }
        let list = self.missing_fonts.entry(clean.to_owned()).or_default();
        if !list.iter().any(|x| x == node_id) {
            list.push(node_id.to_owned());
        }
    }
}

fn collect_reusable(nodes: &[Value], out: &mut HashMap<String, Value>) {
    for n in nodes {
        if n["reusable"].as_bool() == Some(true)
            && let Some(id) = n["id"].as_str()
        {
            out.insert(id.to_owned(), n.clone());
        }
        if let Some(kids) = n["children"].as_array() {
            collect_reusable(kids, out);
        }
    }
}

/// Imports a `.pen` JSON document into `project` on `page_id`.
pub fn import_pen_bytes(
    project: &mut Project,
    project_dir: &Path,
    page_id: &str,
    bytes: &[u8],
    source: &str,
    origin: &str,
) -> Result<ImportReport, String> {
    let started = Instant::now();
    let doc: Value = serde_json::from_slice(bytes).map_err(|e| format!("not a valid .pen JSON file: {e}"))?;
    let version = doc["version"].as_str().unwrap_or("unknown");
    let children = doc["children"]
        .as_array()
        .ok_or_else(|| "not a .pen document: missing children array".to_owned())?;

    let project_fonts = read_project_fonts(project_dir);
    let mut vars = HashMap::new();
    let mut tokens = Vec::new();
    if let Some(obj) = doc["variables"].as_object() {
        for (raw_name, def) in obj {
            let clean = raw_name.strip_prefix("--").unwrap_or(raw_name).to_ascii_lowercase();
            let vtype = def["type"].as_str().unwrap_or("string");
            let (light, dark) = parse_pen_var_value(&def["value"], vtype);
            if let Some(l) = light {
                vars.insert(raw_name.clone(), l.clone());
                let kind = match vtype {
                    "color" => TokenKind::Color,
                    "number" => TokenKind::Dimension,
                    _ => TokenKind::Other,
                };
                if !clean.is_empty() {
                    tokens.push(Token {
                        name: clean,
                        kind,
                        light: l,
                        dark,
                        group: Some("pen".into()),
                        ..Default::default()
                    });
                }
            }
        }
    }

    let mut warnings = Vec::new();
    let mut tokens_imported = 0u32;
    for t in tokens {
        match project.put_token(t, None, origin) {
            Ok(_) => tokens_imported += 1,
            Err(e) => warnings.push(format!("skipped .pen variable: {e}")),
        }
    }

    let mut components = HashMap::new();
    collect_reusable(children, &mut components);

    let prefix = format!("{:08x}", rand::random::<u32>());
    let mut ctx = PenCtx {
        project_fonts: &project_fonts,
        vars,
        components,
        missing_fonts: BTreeMap::new(),
        reports: Vec::new(),
        warnings,
        id_counter: 0,
        id_prefix: prefix,
    };

    let mut next_x = next_frame_x(project, page_id);
    let mut frame_ids = Vec::new();
    let mut components_imported = 0u32;

    for node in children {
        if node["visible"].as_bool() == Some(false) {
            continue;
        }
        let name = node["name"].as_str().filter(|s| !s.is_empty()).unwrap_or("Frame");
        let w = ctx.resolve_num(&node["width"]).unwrap_or(360.0).max(1.0);
        let h = ctx.resolve_num(&node["height"]).unwrap_or(240.0).max(1.0);
        let fbox = FrameBox { x: next_x, y: 80.0, w: w.round(), h: h.round() };
        next_x += w.round() + 120.0;

        let Ok(fid) = project.create_frame(page_id, origin, Some(name), fbox) else {
            ctx.reports.push(ImportNodeReport {
                node_id: String::new(),
                source_id: node["id"].as_str().unwrap_or_default().to_owned(),
                name: name.to_owned(),
                kind: node["type"].as_str().unwrap_or("frame").to_owned(),
                status: ImportStatus::Failed,
                reason: "failed to create frame".into(),
                fixed: false,
            });
            continue;
        };
        if node["reusable"].as_bool() == Some(true) {
            components_imported += 1;
        }

        let mut styles = vec![
            ("box-sizing".into(), Some("border-box".into())),
            ("position".into(), Some("relative".into())),
        ];
        let mut approx = Vec::new();
        apply_pen_box_styles(node, &mut styles, &mut approx, &ctx, true);

        let is_flow = pen_is_flex(node);
        let mut html = String::new();
        if let Some(kids) = node["children"].as_array() {
            for kid in kids {
                emit_pen_node(kid, is_flow, &mut html, &mut ctx, 0);
            }
        }

        ctx.reports.push(ImportNodeReport {
            node_id: fid.clone(),
            source_id: node["id"].as_str().unwrap_or_default().to_owned(),
            name: name.to_owned(),
            kind: node["type"].as_str().unwrap_or("frame").to_owned(),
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
            ctx.warnings.push(format!("frame \"{name}\": {e}"));
        }
        frame_ids.push(fid);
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
        format: "pen".into(),
        schema_version: format!("pen v{version}"),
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

fn parse_pen_var_value(v: &Value, vtype: &str) -> (Option<String>, Option<String>) {
    let fmt = |x: &Value| -> Option<String> {
        if let Some(s) = x.as_str() {
            Some(s.to_owned())
        } else if let Some(n) = x.as_f64() {
            if vtype == "number" { Some(format!("{n}px")) } else { Some(format!("{n}")) }
        } else {
            None
        }
    };
    if let Some(arr) = v.as_array() {
        let mut light = None;
        let mut dark = None;
        for entry in arr {
            let is_dark = entry["theme"]
                .as_object()
                .is_some_and(|m| m.values().any(|mv| mv.as_str().is_some_and(|s| s.eq_ignore_ascii_case("dark"))));
            if let Some(val) = fmt(&entry["value"]) {
                if is_dark {
                    dark = Some(val);
                } else if light.is_none() {
                    light = Some(val);
                }
            }
        }
        return (light, dark);
    }
    (fmt(v), None)
}

fn pen_is_flex(node: &Value) -> bool {
    let layout = node["layout"].as_str();
    match layout {
        Some("none") => false,
        Some("horizontal" | "vertical") => true,
        _ => node["type"].as_str() == Some("frame")
            && (node.get("gap").is_some()
                || node.get("padding").is_some()
                || node.get("justifyContent").is_some()
                || node.get("alignItems").is_some()),
    }
}

fn apply_pen_box_styles(
    node: &Value,
    styles: &mut Vec<(String, Option<String>)>,
    approx: &mut Vec<String>,
    ctx: &PenCtx<'_>,
    is_root: bool,
) {
    if !is_root {
        if let Some(w) = node.get("width") {
            if w.as_str() == Some("fill_container") {
                styles.push(("flex".into(), Some("1 1 0".into())));
                styles.push(("width".into(), Some("100%".into())));
            } else if let Some(n) = ctx.resolve_num(w) {
                styles.push(("width".into(), Some(format!("{n}px"))));
            }
        }
        if let Some(h) = node.get("height") {
            if h.as_str() == Some("fill_container") {
                styles.push(("height".into(), Some("100%".into())));
            } else if let Some(n) = ctx.resolve_num(h) {
                styles.push(("height".into(), Some(format!("{n}px"))));
            }
        }
    }

    if pen_is_flex(node) {
        styles.push(("display".into(), Some("flex".into())));
        let dir = if node["layout"].as_str() == Some("vertical") { "column" } else { "row" };
        styles.push(("flex-direction".into(), Some(dir.into())));
        if let Some(gap) = node.get("gap").and_then(|v| ctx.resolve_num(v)) {
            styles.push(("gap".into(), Some(format!("{gap}px"))));
        }
        if let Some(pad) = node.get("padding") {
            if let Some(n) = ctx.resolve_num(pad) {
                styles.push(("padding".into(), Some(format!("{n}px"))));
            } else if let Some(arr) = pad.as_array() {
                let nums: Vec<String> = arr
                    .iter()
                    .map(|x| format!("{}px", ctx.resolve_num(x).unwrap_or(0.0)))
                    .collect();
                if !nums.is_empty() {
                    styles.push(("padding".into(), Some(nums.join(" "))));
                }
            }
        }
        if let Some(jc) = node["justifyContent"].as_str() {
            let v = match jc {
                "center" => "center",
                "end" => "flex-end",
                "space_between" => "space-between",
                "space_around" => "space-around",
                _ => "flex-start",
            };
            styles.push(("justify-content".into(), Some(v.into())));
        }
        if let Some(ai) = node["alignItems"].as_str() {
            let v = match ai {
                "center" => "center",
                "end" => "flex-end",
                "stretch" => "stretch",
                _ => "flex-start",
            };
            styles.push(("align-items".into(), Some(v.into())));
        }
    }

    if let Some(fill) = node.get("fill")
        && let Some(c) = ctx.resolve_str(fill)
    {
        styles.push(("background-color".into(), Some(c)));
    }
    if let Some(cr) = node.get("cornerRadius") {
        if let Some(n) = ctx.resolve_num(cr) {
            styles.push(("border-radius".into(), Some(format!("{n}px"))));
        } else if let Some(s) = ctx.resolve_str(cr) {
            styles.push(("border-radius".into(), Some(s)));
        }
    }
    if let Some(st) = node.get("stroke").and_then(Value::as_object) {
        let w = st.get("thickness").and_then(|v| ctx.resolve_num(v)).unwrap_or(1.0);
        if let Some(col) = st.get("fill").and_then(|v| ctx.resolve_str(v)) {
            styles.push(("border".into(), Some(format!("{w}px solid {col}"))));
        }
    }
    if let Some(op) = node["opacity"].as_f64()
        && (op - 1.0).abs() > 1e-3
    {
        styles.push(("opacity".into(), Some(format!("{op}"))));
    }
    if node.get("effect").is_some() || node.get("effects").is_some() {
        approx.push("pen.dev effects simplified".into());
    }
}

fn emit_pen_node(node: &Value, parent_flex: bool, out: &mut String, ctx: &mut PenCtx<'_>, depth: u32) {
    if depth > 48 || node["visible"].as_bool() == Some(false) {
        return;
    }
    let ty = node["type"].as_str().unwrap_or("frame");
    let src_id = node["id"].as_str().unwrap_or_default();
    let name = node["name"].as_str().filter(|s| !s.is_empty()).unwrap_or(ty);

    // Resolve `ref` component instances.
    if ty == "ref"
        && let Some(ref_id) = node["ref"].as_str()
        && let Some(target) = ctx.components.get(ref_id).cloned()
    {
        emit_pen_node(&target, parent_flex, out, ctx, depth + 1);
        return;
    }

    let node_id = ctx.next_id();
    let mut styles = vec![("box-sizing".into(), Some("border-box".into()))];
    let mut approx = Vec::new();
    if !parent_flex {
        styles.push(("position".into(), Some("absolute".into())));
        let x = node["x"].as_f64().unwrap_or(0.0);
        let y = node["y"].as_f64().unwrap_or(0.0);
        styles.push(("left".into(), Some(format!("{x}px"))));
        styles.push(("top".into(), Some(format!("{y}px"))));
    }

    if ty == "path" {
        let w = ctx.resolve_num(&node["width"]).unwrap_or(24.0).max(1.0);
        let h = ctx.resolve_num(&node["height"]).unwrap_or(24.0).max(1.0);
        let d = node["geometry"].as_str().unwrap_or("");
        let fill = node.get("fill").and_then(|v| ctx.resolve_str(v)).unwrap_or_else(|| "none".into());
        let stroke = node["stroke"].get("fill").and_then(|v| ctx.resolve_str(v));
        let sw = node["stroke"].get("thickness").and_then(|v| ctx.resolve_num(v)).unwrap_or(1.5);
        styles.push(("width".into(), Some(format!("{w}px"))));
        styles.push(("height".into(), Some(format!("{h}px"))));
        let st_attr = stroke
            .map(|c| format!(" stroke=\"{}\" stroke-width=\"{sw}\" stroke-linecap=\"round\" stroke-linejoin=\"round\"", esc_attr(&c)))
            .unwrap_or_default();
        out.push_str(&format!(
            "<svg data-b-id=\"{node_id}\" data-b-name=\"{}\" viewBox=\"0 0 {w} {h}\" width=\"{w}\" height=\"{h}\" style=\"{}\"><path d=\"{}\" fill=\"{}\"{st_attr}/></svg>",
            esc_attr(name),
            esc_attr(&join_styles(&styles)),
            esc_attr(d),
            esc_attr(&fill),
        ));
        ctx.reports.push(ImportNodeReport {
            node_id,
            source_id: src_id.to_owned(),
            name: name.to_owned(),
            kind: "path".into(),
            status: ImportStatus::Exact,
            reason: String::new(),
            fixed: false,
        });
        return;
    }

    if ty == "text" {
        styles.push(("margin".into(), Some("0".into())));
        if let Some(col) = node.get("fill").and_then(|v| ctx.resolve_str(v)) {
            styles.push(("color".into(), Some(col)));
        }
        if let Some(ff) = node.get("fontFamily").and_then(|v| ctx.resolve_str(v)) {
            ctx.record_font(&ff, &node_id);
            let val = if ff.starts_with("var(") { ff } else { font_stack(&ff) };
            styles.push(("font-family".into(), Some(val)));
        }
        if let Some(fs) = node.get("fontSize").and_then(|v| ctx.resolve_num(v)) {
            styles.push(("font-size".into(), Some(format!("{fs}px"))));
        }
        if let Some(fw) = node["fontWeight"].as_str().map(str::to_owned).or_else(|| node["fontWeight"].as_u64().map(|n| n.to_string())) {
            styles.push(("font-weight".into(), Some(fw)));
        }
        if let Some(lh) = node.get("lineHeight").and_then(|v| ctx.resolve_num(v)) {
            styles.push(("line-height".into(), Some(format!("{lh:.3}"))));
        }
        if let Some(ta) = node["textAlign"].as_str() {
            styles.push(("text-align".into(), Some(ta.to_owned())));
        }
        let text = node["content"].as_str().unwrap_or("");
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

    if ty == "ellipse" {
        styles.push(("border-radius".into(), Some("9999px".into())));
    }
    apply_pen_box_styles(node, &mut styles, &mut approx, ctx, false);
    let my_flex = pen_is_flex(node);
    if !my_flex && !parent_flex && node["children"].as_array().is_some_and(|a| !a.is_empty()) {
        // already position: absolute
    } else if !my_flex && node["children"].as_array().is_some_and(|a| !a.is_empty()) {
        styles.push(("position".into(), Some("relative".into())));
    }

    ctx.reports.push(ImportNodeReport {
        node_id: node_id.clone(),
        source_id: src_id.to_owned(),
        name: name.to_owned(),
        kind: ty.to_owned(),
        status: if approx.is_empty() { ImportStatus::Exact } else { ImportStatus::Approximated },
        reason: approx.join("; "),
        fixed: false,
    });

    out.push_str(&format!(
        "<div data-b-id=\"{node_id}\" data-b-name=\"{}\" style=\"{}\">",
        esc_attr(name),
        esc_attr(&join_styles(&styles)),
    ));
    if let Some(kids) = node["children"].as_array() {
        for kid in kids {
            emit_pen_node(kid, my_flex, out, ctx, depth + 1);
        }
    }
    out.push_str("</div>");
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
    styles
        .iter()
        .filter_map(|(k, v)| v.as_ref().map(|v| format!("{k}: {v}")))
        .collect::<Vec<_>>()
        .join("; ")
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

    #[test]
    fn imports_pen_document_with_variables_and_auto_layout() {
        let pen = r##"{
          "version": "2.8",
          "children": [
            {
              "type": "frame",
              "id": "btn1",
              "name": "Primary Button",
              "reusable": true,
              "width": 160,
              "height": 44,
              "fill": "$--brand",
              "cornerRadius": 10,
              "layout": "horizontal",
              "gap": 8,
              "padding": [10, 20],
              "justifyContent": "center",
              "alignItems": "center",
              "children": [
                {
                  "type": "text",
                  "id": "lbl1",
                  "name": "Label",
                  "content": "Continue",
                  "fill": "#ffffff",
                  "fontFamily": "SF Pro Text",
                  "fontSize": 14,
                  "fontWeight": "600"
                }
              ]
            }
          ],
          "variables": {
            "--brand": {
              "type": "color",
              "value": [
                { "value": "#2068cb" },
                { "value": "#58a2f2", "theme": { "Mode": "Dark" } }
              ]
            }
          }
        }"##;
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("Pen.beryl");
        let mut project = Project::create(&dir, "Pen").unwrap();
        let page = project.pages()[0].id.clone();

        let rep = import_pen_bytes(&mut project, &dir, &page, pen.as_bytes(), "button.pen", "user:local").unwrap();
        assert_eq!(rep.frame_ids.len(), 1);
        assert_eq!(rep.tokens_imported, 1);
        assert_eq!(rep.components_imported, 1);
        assert_eq!(rep.failed, 0);
        assert_eq!(rep.missing_fonts.len(), 1);
        assert_eq!(rep.missing_fonts[0].family, "SF Pro Text");
        assert_eq!(rep.missing_fonts[0].suggested_swap, "Inter");
    }
}
