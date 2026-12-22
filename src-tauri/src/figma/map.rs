// SPDX-License-Identifier: AGPL-3.0-only
//! Maps decoded Figma documents (`.fig` files and `(figmeta)`/`(figma)` clipboard payloads) to
//! editable Beryl frames, layers, tokens, components and an honest per-node [`ImportReport`]
//! (BUILD §11, D-176).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::rc::Rc;
use std::time::Instant;

use base64::Engine as _;
use beryl_core::design::{Token, TokenKind, TypeStyle};
use beryl_core::model::FrameBox;
use beryl_core::ops::{Entries, Op, OpsRequest, Position};
use beryl_core::project::{Adoption, Project};
use open_pencil_fig::expand::{Expansion, OccurrenceId};
use open_pencil_fig::index::{RecordFlags, guid_string};
use open_pencil_fig::model::{
    BlendMode, Color, ConstraintType, Effect, EffectType, ImageScaleMode, Matrix, NodeChange,
    NodeType, NumberUnits, Paint, PaintType, StackAlign, StackCounterAlign, StackJustify,
    StackMode, StackPositioning, StackSize, StackWrap, StrokeAlign, TextAlignHorizontal,
    TextAlignVertical, TextAutoResize, TextCase, TextDecoration, TextTruncation,
    VariableResolvedDataType, WindingRule,
};
use open_pencil_fig::{Document, Kind, Properties, container};
use regex::Regex;

use crate::figma::report::{
    ImportNodeReport, ImportReport, ImportStatus, MissingFont, font_stack, is_available_font,
    suggest_font_swap,
};
use crate::mcp::assets;

/// Extracted `(figmeta)` / `(figma)` binary payload from Figma's clipboard `text/html`.
pub struct ClipboardPayload {
    pub bytes: Vec<u8>,
    pub file_key: String,
    pub data_type: String,
}

/// Parses Figma's clipboard HTML (`<!--(figmeta)...(/figmeta)--><!--(figma)...(/figma)-->`).
pub fn parse_clipboard_html(html: &str) -> Result<ClipboardPayload, String> {
    let meta_re = Regex::new(r"\(figmeta\)([\s\S]*?)\(/figmeta\)").map_err(|e| e.to_string())?;
    let fig_re = Regex::new(r"\(figma\)([\s\S]*?)\(/figma\)").map_err(|e| e.to_string())?;
    let meta_b64 = meta_re
        .captures(html)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().trim())
        .ok_or_else(|| "clipboard HTML does not contain a (figmeta) marker".to_owned())?;
    let fig_b64 = fig_re
        .captures(html)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().trim())
        .ok_or_else(|| "clipboard HTML does not contain a (figma) marker".to_owned())?;

    let clean_meta: String = meta_b64.chars().filter(|c| !c.is_whitespace()).collect();
    let clean_fig: String = fig_b64.chars().filter(|c| !c.is_whitespace()).collect();

    let meta_bytes = base64::engine::general_purpose::STANDARD
        .decode(&clean_meta)
        .map_err(|e| format!("invalid (figmeta) base64: {e}"))?;
    let meta_val: serde_json::Value = serde_json::from_slice(&meta_bytes)
        .map_err(|e| format!("invalid (figmeta) JSON: {e}"))?;
    let file_key = meta_val["fileKey"].as_str().unwrap_or_default().to_owned();
    let data_type = meta_val["dataType"].as_str().unwrap_or_default().to_owned();

    let bytes = base64::engine::general_purpose::STANDARD
        .decode(&clean_fig)
        .map_err(|e| format!("invalid (figma) base64: {e}"))?;

    Ok(ClipboardPayload { bytes, file_key, data_type })
}

/// Decodes a Figma `commandsBlob` binary buffer into an SVG path `d` string.
/// Commands: 0 = Z, 1 = M x y, 2 = L x y, 3 = Q cx cy x y, 4 = C x1 y1 x2 y2 x y (f32 LE).
pub fn decode_commands_blob(blob: &[u8]) -> Option<String> {
    let mut out = String::new();
    let mut i = 0usize;
    let f32_at = |at: usize| -> Option<f32> {
        let b = blob.get(at..at + 4)?;
        Some(f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    let push_num = |s: &mut String, v: f32| {
        if !v.is_finite() {
            s.push('0');
            return;
        }
        let r = (v * 100.0).round() / 100.0;
        if (r - r.round()).abs() < 1e-4 {
            s.push_str(&format!("{}", r.round() as i64));
        } else {
            let mut tmp = format!("{r:.2}");
            while tmp.ends_with('0') {
                tmp.pop();
            }
            if tmp.ends_with('.') {
                tmp.pop();
            }
            s.push_str(&tmp);
        }
    };
    while i < blob.len() {
        let cmd = blob[i];
        i += 1;
        match cmd {
            0 => {
                if !out.is_empty() {
                    out.push(' ');
                }
                out.push('Z');
            }
            1 | 2 => {
                let x = f32_at(i)?;
                let y = f32_at(i + 4)?;
                i += 8;
                if !out.is_empty() {
                    out.push(' ');
                }
                out.push(if cmd == 1 { 'M' } else { 'L' });
                push_num(&mut out, x);
                out.push(' ');
                push_num(&mut out, y);
            }
            3 => {
                let cx = f32_at(i)?;
                let cy = f32_at(i + 4)?;
                let x = f32_at(i + 8)?;
                let y = f32_at(i + 12)?;
                i += 16;
                if !out.is_empty() {
                    out.push(' ');
                }
                out.push('Q');
                push_num(&mut out, cx);
                out.push(' ');
                push_num(&mut out, cy);
                out.push(' ');
                push_num(&mut out, x);
                out.push(' ');
                push_num(&mut out, y);
            }
            4 => {
                let x1 = f32_at(i)?;
                let y1 = f32_at(i + 4)?;
                let x2 = f32_at(i + 8)?;
                let y2 = f32_at(i + 12)?;
                let x = f32_at(i + 16)?;
                let y = f32_at(i + 20)?;
                i += 24;
                if !out.is_empty() {
                    out.push(' ');
                }
                out.push('C');
                push_num(&mut out, x1);
                out.push(' ');
                push_num(&mut out, y1);
                out.push(' ');
                push_num(&mut out, x2);
                out.push(' ');
                push_num(&mut out, y2);
                out.push(' ');
                push_num(&mut out, x);
                out.push(' ');
                push_num(&mut out, y);
            }
            _ => return if out.is_empty() { None } else { Some(out) },
        }
    }
    if out.is_empty() { None } else { Some(out) }
}

/// Imports a `.fig` archive/canvas or clipboard buffer into `project` on `page_id`.
pub fn import_fig_bytes(
    project: &mut Project,
    project_dir: &Path,
    page_id: &str,
    bytes: &[u8],
    source: &str,
    format: &str,
    origin: &str,
) -> Result<ImportReport, String> {
    import_fig_bytes_with(project, project_dir, page_id, bytes, source, format, origin, true)
}

/// [`import_fig_bytes`], optionally leaving Figma components as plain layers (`link: false`),
/// as tests compare the two to prove that linking never changes how a design looks.
#[allow(clippy::too_many_arguments)]
pub fn import_fig_bytes_with(
    project: &mut Project,
    project_dir: &Path,
    page_id: &str,
    bytes: &[u8],
    source: &str,
    format: &str,
    origin: &str,
    link: bool,
) -> Result<ImportReport, String> {
    let started = Instant::now();
    let doc = Document::open(bytes).map_err(|e| format!("could not read Figma data: {e}"))?;
    let archive_images = container::read_archive_images(bytes);
    let blobs = doc.blobs();

    let kind_label = match doc.kind {
        Kind::Design => "fig-kiwi",
        Kind::Board => "fig-jam",
        Kind::Slides => "fig-deck",
    };
    let schema_version = format!("{kind_label} v{}", doc.version);

    let project_fonts = read_project_fonts(project_dir);
    let mut ctx = MapCtx {
        project_dir,
        blobs: &blobs,
        archive_images: &archive_images,
        imported_images: HashMap::new(),
        project_fonts: &project_fonts,
        missing_fonts: BTreeMap::new(),
        reports: Vec::new(),
        warnings: Vec::new(),
        materials: Vec::new(),
        id_counter: 0,
        id_prefix: short_id_prefix(),
        var_tokens: HashMap::new(),
        symbols: Vec::new(),
        current_set: None,
        instances: Vec::new(),
        fixed: HashSet::new(),
    };

    // 1. Extract Figma variables & colour/text styles into Beryl tokens.
    let tokens_imported = import_variables_and_styles(&doc, project, origin, &mut ctx);

    // 2. Find pages or top-level frames to import.
    let mut frame_ids = Vec::new();

    // Position new frames to the right of existing frames on the target page.
    let mut next_x = next_frame_x(project, page_id);
    let base_y = 80.0;

    if !doc.index.pages.is_empty() {
        // Import the first non-internal page (skipping "Internal Only Canvas" when another page exists).
        let page_idx = pick_best_page(&doc);
        if let Some(expansion) = doc.expand_page(page_idx) {
            let props = doc
                .properties(&expansion)
                .map_err(|e| format!("could not resolve Figma properties: {e}"))?;
            let root = OccurrenceId(0);
            let top_children: Vec<OccurrenceId> = expansion.children_of(root).collect();
            // Collect visual top-level nodes on this page.
            let mut loose_nodes: Vec<(OccurrenceId, Rc<NodeChange>)> = Vec::new();
            for occ in top_children {
                let Ok(nc) = props.of(occ) else {
                    ctx.push_failed("", "Unknown", "unknown", "failed to decode node properties");
                    continue;
                };
                if nc.visible() == Some(false) {
                    continue;
                }
                let ty = nc.r#type().cloned().unwrap_or(NodeType::None);
                match ty {
                    NodeType::Frame | NodeType::Symbol | NodeType::Section => {
                        if let Some(fid) = place_top_frame(
                            project,
                            page_id,
                            origin,
                            &expansion,
                            &props,
                            occ,
                            &nc,
                            &mut next_x,
                            base_y,
                            &mut ctx,
                        ) {
                            frame_ids.push(fid);
                        }
                    }
                    NodeType::Document
                    | NodeType::Canvas
                    | NodeType::Variable
                    | NodeType::VariableSet
                    | NodeType::Slice
                    | NodeType::None => {}
                    _ => {
                        // Top-level shape/group/instance/text/component: wrap into a container frame below.
                        loose_nodes.push((occ, nc));
                    }
                }
            }
            if !loose_nodes.is_empty()
                && let Some(fid) = place_loose_group(
                    project,
                    page_id,
                    origin,
                    &expansion,
                    &props,
                    &loose_nodes,
                    source,
                    &mut next_x,
                    base_y,
                    &mut ctx,
                )
            {
                frame_ids.push(fid);
            }
        }
    } else {
        // Clipboard fragments sometimes have no Canvas page record: expand top-level records directly.
        let roots: Vec<_> = doc
            .index
            .records
            .iter_enumerated()
            .filter(|(_, r)| {
                !r.flags.contains(RecordFlags::DELETED_STYLE)
                    && !r.flags.contains(RecordFlags::STYLE)
                    && (r.parent == open_pencil_fig::index::NO_GUID
                        || doc.index.find(r.parent).is_none())
            })
            .map(|(rid, r)| (rid, r.guid))
            .collect();
        for (_, guid) in roots {
            if let Some(expansion) = doc.expand_record(guid)
                && let Ok(props) = doc.properties(&expansion)
            {
                let root = OccurrenceId(0);
                if let Ok(nc) = props.of(root)
                    && let Some(fid) = place_top_frame(
                        project,
                        page_id,
                        origin,
                        &expansion,
                        &props,
                        root,
                        &nc,
                        &mut next_x,
                        base_y,
                        &mut ctx,
                    )
                {
                    frame_ids.push(fid);
                }
            }
        }
    }

    // 3. Figma components become Beryl components, and their instances real instances.
    let components_imported = if link { link_components(project, page_id, origin, &mut ctx) } else { 0 };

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

    let report_id = format!("imp-{}", short_id_prefix());
    Ok(ImportReport {
        id: report_id,
        project: project.info().id,
        page: page_id.to_owned(),
        source: source.to_owned(),
        format: format.to_owned(),
        schema_version,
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

fn short_id_prefix() -> String {
    use rand::Rng as _;
    let n: u32 = rand::rng().random();
    format!("{n:08x}")
}

fn read_project_fonts(project_dir: &Path) -> Vec<String> {
    let manifest_path = project_dir.join("assets").join("manifest.json");
    let Ok(raw) = std::fs::read_to_string(manifest_path) else {
        return Vec::new();
    };
    let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return Vec::new();
    };
    val["items"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter(|x| x["kind"].as_str() == Some("font"))
                .filter_map(|x| x["family"].as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

fn occ_guid(expansion: &Expansion<'_>, occ: OccurrenceId) -> String {
    let rec_id = expansion.occurrences[occ].record;
    guid_string(expansion.index().records[rec_id].guid)
}

fn next_frame_x(project: &mut Project, page_id: &str) -> f64 {
    let Ok(pg) = project.page(page_id) else {
        return 80.0;
    };
    pg.frames()
        .iter()
        .filter_map(|id| pg.node(id).and_then(|n| n.frame).map(|f| f.x + f.w))
        .fold(None::<f64>, |acc, r| Some(acc.map_or(r, |a| a.max(r))))
        .map_or(80.0, |max_r| max_r + 120.0)
}

fn pick_best_page(doc: &Document) -> usize {
    for (idx, &rid) in doc.index.pages.iter().enumerate() {
        if let Ok(nc) = doc.record(rid) {
            let name = nc.name().map(|s| s.as_str()).unwrap_or_default();
            if !name.eq_ignore_ascii_case("Internal Only Canvas") {
                return idx;
            }
        }
    }
    0
}

type PendingMaterial = (String, Vec<(String, Option<String>)>);

/// A Figma main component as placed: its GUID, the Beryl layer holding it, its name, and the
/// component set (GUID, name) it is a variant of.
struct PlacedSymbol {
    guid: String,
    id: String,
    name: String,
    set: Option<(String, String)>,
}

struct MapCtx<'a> {
    project_dir: &'a Path,
    blobs: &'a [Vec<u8>],
    archive_images: &'a HashMap<String, Vec<u8>>,
    imported_images: HashMap<String, String>,
    project_fonts: &'a [String],
    missing_fonts: BTreeMap<String, Vec<String>>,
    reports: Vec<ImportNodeReport>,
    warnings: Vec<String>,
    materials: Vec<PendingMaterial>,
    id_counter: u32,
    id_prefix: String,
    /// Token names of the file's colour variables, by the variable's packed GUID.
    var_tokens: HashMap<u64, String>,
    /// Figma main components as placed, in document order.
    symbols: Vec<PlacedSymbol>,
    /// The component set (Figma GUID, name) the next placed layer is a direct child of.
    current_set: Option<(String, String)>,
    /// Figma instances as placed, outermost first: (Beryl layer id, their component's GUID).
    instances: Vec<(String, String)>,
    /// Layers held at a fixed position inside an Auto Layout frame (D-252).
    fixed: HashSet<String>,
}

impl<'a> MapCtx<'a> {
    /// A solid paint's colour: `var(--token)` when it is bound to an imported variable.
    fn paint_color(&self, p: &Paint, c: &Color) -> String {
        let opacity = p.opacity.unwrap_or(1.0);
        let token = p
            .color_var
            .as_ref()
            .and_then(|v| v.value.as_ref())
            .and_then(|v| v.alias.as_ref())
            .and_then(|a| a.guid.as_ref())
            .and_then(|g| self.var_tokens.get(&g.packed()));
        match token {
            Some(t) if opacity >= 0.999 => format!("var(--{t})"),
            Some(t) => format!("color-mix(in srgb, var(--{t}) {}%, transparent)", fmt_num(opacity * 100.0)),
            None => fmt_color(c, opacity),
        }
    }

    fn next_id(&mut self) -> String {
        self.id_counter += 1;
        // 8-char stable unique id (`f` + 3 hex from prefix + 4 hex counter).
        format!("f{}{:04x}", &self.id_prefix[..3], self.id_counter & 0xffff)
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

    fn push_report(
        &mut self,
        node_id: &str,
        source_id: &str,
        name: &str,
        kind: &str,
        status: ImportStatus,
        reason: &str,
    ) {
        self.reports.push(ImportNodeReport {
            node_id: node_id.to_owned(),
            source_id: source_id.to_owned(),
            name: name.to_owned(),
            kind: kind.to_owned(),
            status,
            reason: reason.to_owned(),
            fixed: self.fixed.contains(node_id),
        });
    }

    fn push_failed(&mut self, source_id: &str, name: &str, kind: &str, reason: &str) {
        self.push_report("", source_id, name, kind, ImportStatus::Failed, reason);
    }

    /// Saves an image from `.fig` archive `images/<hash>` or `dataBlob` into `<project>/assets/`.
    fn resolve_image(&mut self, paint: &Paint) -> Option<String> {
        let img = paint.image.as_deref()?;
        if let Some(hash_bytes) = img.hash.as_deref() {
            let hex: String = hash_bytes.iter().map(|b| format!("{b:02x}")).collect();
            if let Some(cached) = self.imported_images.get(&hex) {
                return Some(cached.clone());
            }
            if let Some(raw) = self.archive_images.get(&hex) {
                let stem = img.name.as_deref().unwrap_or(&hex[..hex.len().min(8)]);
                if let Ok(v) = assets::import_asset_bytes(
                    self.project_dir,
                    raw.clone(),
                    None,
                    "figma-import",
                    Some("user-provided"),
                    None,
                    Some(stem),
                ) && let Some(url) = v["url"].as_str()
                {
                    let url = url.to_owned();
                    self.imported_images.insert(hex, url.clone());
                    return Some(url);
                }
            }
        }
        if let Some(blob_idx) = img.data_blob
            && let Some(raw) = self.blobs.get(blob_idx as usize)
        {
            let key = format!("blob-{blob_idx}");
            if let Some(cached) = self.imported_images.get(&key) {
                return Some(cached.clone());
            }
            let stem = img.name.as_deref().unwrap_or(&key);
            if let Ok(v) = assets::import_asset_bytes(
                self.project_dir,
                raw.clone(),
                None,
                "figma-import",
                Some("user-provided"),
                None,
                Some(stem),
            ) && let Some(url) = v["url"].as_str()
            {
                let url = url.to_owned();
                self.imported_images.insert(key, url.clone());
                return Some(url);
            }
        }
        None
    }
}

/// Imports Figma `VariableSet`/`Variable` and `Style` records into project tokens.
fn import_variables_and_styles(
    doc: &Document,
    project: &mut Project,
    origin: &str,
    ctx: &mut MapCtx<'_>,
) -> u32 {
    let mut mode_names: HashMap<u64, Vec<(u64, String)>> = HashMap::new();
    let mut tokens: Vec<Token> = Vec::new();
    let mut seen_names: HashSet<String> = HashSet::new();

    // First pass: collect variable set modes.
    for (rid, rec) in doc.index.records.iter_enumerated() {
        let Ok(nc) = doc.record(rid) else { continue };
        if nc.r#type() == Some(&NodeType::VariableSet)
            && let Some(modes) = nc.variable_set_modes()
        {
            let list: Vec<(u64, String)> = modes
                .iter()
                .filter_map(|m| {
                    let id = m.id.as_ref()?.packed();
                    let name = m.name.clone().unwrap_or_default();
                    Some((id, name))
                })
                .collect();
            mode_names.insert(rec.guid, list);
        }
    }

    // Second pass: variables + paint/text styles.
    for (rid, rec) in doc.index.records.iter_enumerated() {
        if rec.flags.contains(RecordFlags::DELETED_STYLE) {
            continue;
        }
        let Ok(nc) = doc.record(rid) else { continue };
        let ty = nc.r#type().cloned().unwrap_or(NodeType::None);

        if ty == NodeType::Variable {
            let raw_name = nc.name().map(|s| s.as_str()).unwrap_or_default();
            let slug = token_slug(raw_name);
            if slug.is_empty() || !seen_names.insert(slug.clone()) {
                continue;
            }
            let set_modes = nc
                .variable_set_id()
                .and_then(|s| s.guid.as_ref())
                .and_then(|g| mode_names.get(&g.packed()));
            let Some(entries) = nc.variable_data_values().and_then(|v| v.entries.as_ref()) else {
                continue;
            };
            let resolved = nc.variable_resolved_type().cloned();
            let mut light = None::<String>;
            let mut dark = None::<String>;
            for entry in entries {
                let Some(val) = entry.variable_data.as_ref().and_then(|d| d.value.as_deref()) else {
                    continue;
                };
                let formatted = if let Some(c) = &val.color_value {
                    Some(fmt_color(c, 1.0))
                } else if let Some(f) = val.float_value {
                    if matches!(resolved, Some(VariableResolvedDataType::Float)) {
                        Some(format!("{}px", fmt_num(f)))
                    } else {
                        Some(fmt_num(f))
                    }
                } else {
                    val.text_value.clone()
                };
                let Some(formatted) = formatted else { continue };
                let mode_id = entry.mode_id.as_ref().map(|g| g.packed()).unwrap_or(0);
                let is_dark = set_modes
                    .and_then(|ms| ms.iter().find(|(id, _)| *id == mode_id))
                    .is_some_and(|(_, n)| n.to_ascii_lowercase().contains("dark"));
                if is_dark {
                    dark = Some(formatted);
                } else if light.is_none() {
                    light = Some(formatted);
                }
            }
            if let Some(light_val) = light {
                if matches!(resolved, Some(VariableResolvedDataType::Color))
                    && let Some(g) = nc.guid()
                {
                    ctx.var_tokens.insert(g.packed(), slug.clone());
                }
                let kind = match resolved {
                    Some(VariableResolvedDataType::Color) => TokenKind::Color,
                    Some(VariableResolvedDataType::Float) => TokenKind::Dimension,
                    _ => TokenKind::Other,
                };
                tokens.push(Token {
                    name: slug,
                    kind,
                    light: light_val,
                    dark,
                    group: Some("figma".into()),
                    ..Default::default()
                });
            }
        } else if rec.flags.contains(RecordFlags::STYLE) {
            let raw_name = nc.name().map(|s| s.as_str()).unwrap_or_default();
            let slug = token_slug(raw_name);
            if slug.is_empty() || !seen_names.insert(slug.clone()) {
                continue;
            }
            // Colour style
            if let Some(paints) = nc.fill_paints()
                && let Some(p) = paints.iter().find(|p| p.visible != Some(false))
                && p.r#type == Some(PaintType::Solid)
                && let Some(c) = &p.color
            {
                tokens.push(Token {
                    name: slug,
                    kind: TokenKind::Color,
                    light: fmt_color(c, p.opacity.unwrap_or(1.0)),
                    group: Some("figma".into()),
                    ..Default::default()
                });
            } else if let Some(size) = nc.font_size() {
                let family = nc
                    .font_name()
                    .map(|f| f.family.clone())
                    .unwrap_or_else(|| "Geist".into());
                let weight = nc
                    .font_name()
                    .map(|f| style_to_weight(&f.style).to_string())
                    .unwrap_or_else(|| "400".into());
                let lh = nc
                    .line_height()
                    .and_then(|n| fmt_line_height(n, size))
                    .unwrap_or_else(|| "1.4".into());
                let tracking = nc
                    .letter_spacing()
                    .and_then(fmt_letter_spacing)
                    .unwrap_or_default();
                let stack = font_stack(&family);
                tokens.push(Token {
                    name: slug,
                    kind: TokenKind::Typography,
                    light: format!("{weight} {}px/{lh} {stack}", fmt_num(size)),
                    typography: Some(TypeStyle {
                        family: stack,
                        size: format!("{}px", fmt_num(size)),
                        weight,
                        line_height: lh,
                        tracking,
                    }),
                    group: Some("figma".into()),
                    ..Default::default()
                });
            }
        }
    }

    if tokens.is_empty() {
        return 0;
    }
    let mut count = 0u32;
    for t in tokens {
        match project.put_token(t, None, origin) {
            Ok(_) => count += 1,
            Err(e) => ctx.warnings.push(format!("skipped Figma token: {e}")),
        }
    }
    count
}

fn token_slug(raw: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = true;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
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

/// Makes each placed Figma main component a Beryl component and links each placed instance to
/// it, keeping what the instance changes as overrides. What cannot be linked stays plain layers
/// that look the same, and the report says so. Returns how many components were made.
fn link_components(project: &mut Project, page_id: &str, origin: &str, ctx: &mut MapCtx<'_>) -> u32 {
    // Each Figma main component's Beryl component, with the property values it stands for.
    let mut cids: HashMap<String, (String, Vec<(String, String)>)> = HashMap::new();
    let mut made = 0u32;
    let mut separate = 0u32;
    let make = |project: &mut Project, sym: &PlacedSymbol, name: &str, ctx: &mut MapCtx<'_>| match project.create_component(page_id, &sym.id, Some(name), origin) {
        Ok(c) => Some(c.id),
        Err(e) => {
            ctx.warnings.push(format!("Component \"{}\" came in as plain layers: {e}", sym.name));
            None
        }
    };
    // Component sets, in the order they appear, with their variants.
    let symbols = std::mem::take(&mut ctx.symbols);
    let mut sets: Vec<((String, String), Vec<&PlacedSymbol>)> = Vec::new();
    for sym in &symbols {
        match &sym.set {
            Some(set) => match sets.iter_mut().find(|(k, _)| k == set) {
                Some((_, v)) => v.push(sym),
                None => sets.push((set.clone(), vec![sym])),
            },
            None => {
                if let Some(cid) = make(project, sym, &sym.name, ctx) {
                    made += 1;
                    cids.insert(sym.guid.clone(), (cid, Vec::new()));
                }
            }
        }
    }
    for ((_, set_name), variants) in sets {
        let parsed: Option<Vec<Vec<(String, String)>>> = variants.iter().map(|v| variant_values(&v.name)).collect();
        let keys = |vals: &[(String, String)]| vals.iter().map(|(k, _)| k.clone()).collect::<Vec<_>>();
        let usable = parsed.as_ref().filter(|p| p.len() > 1 && p.iter().all(|v| keys(v) == keys(&p[0])));
        let Some(values) = usable else {
            // Not a set of property = value variants: each is a component of its own.
            for sym in variants {
                if let Some(cid) = make(project, sym, &sym.name, ctx) {
                    made += 1;
                    cids.insert(sym.guid.clone(), (cid, Vec::new()));
                }
            }
            continue;
        };
        // The set's first variant is the main; the others are what they change on it.
        let Some(cid) = make(project, variants[0], &set_name, ctx) else { continue };
        made += 1;
        let props = keys(&values[0])
            .into_iter()
            .map(|k| {
                let mut options: Vec<String> = Vec::new();
                for v in values {
                    if let Some((_, x)) = v.iter().find(|(n, _)| n == &k)
                        && !options.contains(x)
                    {
                        options.push(x.clone());
                    }
                }
                let default = values[0].iter().find(|(n, _)| n == &k).map(|(_, x)| x.clone()).unwrap_or_default();
                beryl_core::components::PropDef { name: k, kind: beryl_core::components::PropKind::Variant, default, options, targets: Vec::new() }
            })
            .collect();
        if let Some(mut c) = project.component(&cid) {
            c.props = props;
            if let Err(e) = project.put_component(c, origin) {
                ctx.warnings.push(format!("the variants of \"{set_name}\" were not combined: {e}"));
            }
        }
        cids.insert(variants[0].guid.clone(), (cid.clone(), values[0].clone()));
        for (sym, when) in variants.iter().zip(values).skip(1) {
            let combined = matches!(project.add_variant_from(page_id, &cid, &sym.id, when, origin), Ok(true))
                && matches!(project.adopt_instance(page_id, &sym.id, &cid, when, origin), Ok(Adoption::Linked));
            if combined {
                cids.insert(sym.guid.clone(), (cid.clone(), when.clone()));
            } else if let Some(own) = make(project, sym, &sym.name, ctx) {
                // Its layers differ from the main's: it stays a component of its own.
                separate += 1;
                made += 1;
                cids.insert(sym.guid.clone(), (own, Vec::new()));
            }
        }
        // Offer only the values that came in as variants of this component.
        if let Some(mut c) = project.component(&cid) {
            let held = |k: &str, x: &str| c.variants.iter().any(|v| v.when.iter().any(|(n, y)| n == k && y == x));
            let props: Vec<_> = c
                .props
                .iter()
                .cloned()
                .map(|mut p| {
                    let default = p.default.clone();
                    p.options.retain(|o| *o == default || held(&p.name, o));
                    p
                })
                .filter(|p| p.options.len() > 1)
                .collect();
            if props != c.props {
                let kept: Vec<String> = props.iter().map(|p| p.name.clone()).collect();
                c.props = props;
                for v in &mut c.variants {
                    v.when.retain(|(k, _)| kept.contains(k));
                }
                c.variants.retain(|v| !v.when.is_empty());
                if let Err(e) = project.put_component(c, origin) {
                    ctx.warnings.push(format!("the variants of \"{set_name}\" were not tidied: {e}"));
                }
            }
        }
    }
    let (mut differ, mut elsewhere) = (0u32, 0u32);
    let instances = std::mem::take(&mut ctx.instances);
    let nested: HashSet<String> = instances.iter().map(|(id, _)| id.clone()).collect();
    for (id, of) in instances {
        let Some((cid, values)) = cids.get(&of) else {
            elsewhere += 1;
            continue;
        };
        // An instance nested in one already linked is part of that one.
        if matches!(project.instance_of(page_id, &id), Ok(Some(_))) {
            continue;
        }
        // Where a copy swapped a nested instance for other content, that layer of the main
        // becomes a slot (each instance's own content), as Figma's instance swap means.
        let mut tries = 0;
        let linked = loop {
            match project.adopt_instance(page_id, &id, cid, values, origin) {
                Ok(Adoption::Linked) => break true,
                Ok(Adoption::Differs(at)) if tries < 8 => {
                    tries += 1;
                    let Some(slot) = slot_point(project, page_id, &at, &nested) else { break false };
                    if !make_slot(project, page_id, &slot, origin) {
                        break false;
                    }
                }
                Ok(_) => break false,
                Err(e) => {
                    ctx.warnings.push(format!("an instance stayed plain layers: {e}"));
                    break false;
                }
            }
        };
        differ += u32::from(!linked);
    }
    let n = |k: u32, one: &str, many: &str| format!("{k} {}", if k == 1 { one } else { many });
    if differ > 0 {
        ctx.warnings.insert(0, format!("{} no longer match their component's layers, so they came in as plain layers that look the same.", n(differ, "instance", "instances")));
    }
    if elsewhere > 0 {
        ctx.warnings.insert(0, format!("{} use components from a library or file not in this import, so they came in as plain layers that look the same.", n(elsewhere, "instance", "instances")));
    }
    if separate > 0 {
        ctx.warnings.push(format!("{} differ from their set's first variant in their layers, not just their styles, so they came in as components of their own.", n(separate, "variant", "variants")));
    }
    made
}

/// A variant's property values from its Figma name, `Size=Large, State=Hover`, as names Beryl
/// accepts (letters, digits, spaces, - and _). `None` when the name is not in that form.
fn variant_values(name: &str) -> Option<Vec<(String, String)>> {
    let clean = |s: &str| -> String {
        let t: String = s.trim().chars().map(|c| if c.is_alphanumeric() || matches!(c, ' ' | '-' | '_') { c } else { '-' }).collect();
        t.trim_matches('-').trim().to_owned()
    };
    let mut out = Vec::new();
    for part in name.split(',') {
        let (k, v) = part.split_once('=')?;
        let (k, v) = (clean(k), clean(v));
        if k.is_empty() || v.is_empty() || out.iter().any(|(x, _): &(String, String)| x.eq_ignore_ascii_case(&k)) {
            return None;
        }
        out.push((k, v));
    }
    (!out.is_empty()).then_some(out)
}

/// Where a copy parts from its main at main layer `at`, the layer that becomes a slot: the
/// nearest one, from `at` up, that came from a Figma instance (an instance swap), else the
/// nearest container (a Figma slot, or a drawing the copy changed). Never the main's root.
fn slot_point(project: &mut Project, page_id: &str, at: &str, instances: &HashSet<String>) -> Option<String> {
    let page = project.page(page_id).ok()?;
    let mut chain = Vec::new();
    let mut cur = Some(at.to_owned());
    while let Some(id) = cur {
        let n = page.node(&id)?;
        if beryl_core::components::link(&n, "component").is_some() {
            break;
        }
        cur = n.parent.clone();
        chain.push(n);
    }
    let free = |n: &&beryl_core::model::NodeData| beryl_core::components::link(n, "slot").is_none();
    chain
        .iter()
        .filter(free)
        .find(|n| instances.contains(&n.id))
        .or_else(|| chain.iter().filter(free).find(|n| n.kind == beryl_core::model::Kind::El))
        .map(|n| n.id.clone())
}

/// Makes a layer of a main component a slot named after the layer.
fn make_slot(project: &mut Project, page_id: &str, id: &str, origin: &str) -> bool {
    let Ok(page) = project.page(page_id) else { return false };
    let (Some(n), Some(frame)) = (page.node(id), page.frame_of(id)) else { return false };
    let mut name: String = n.name.unwrap_or_default().chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' }).collect();
    name = name.trim_matches('-').chars().take(64).collect();
    if name.is_empty() {
        name = "slot".into();
    }
    let op = Op::SetLink { ids: vec![id.to_owned()], link: Entries(vec![("slot".into(), Some(name))]) };
    project.apply_ops(page_id, &OpsRequest { frame, rev: None, ops: vec![op], mutation_id: None }, origin).is_ok()
}

#[allow(clippy::too_many_arguments)]
fn place_top_frame(
    project: &mut Project,
    page_id: &str,
    origin: &str,
    expansion: &Expansion<'_>,
    props: &Properties<'_>,
    occ: OccurrenceId,
    nc: &NodeChange,
    next_x: &mut f64,
    base_y: f64,
    ctx: &mut MapCtx<'_>,
) -> Option<String> {
    let name = nc
        .name()
        .map(|s| s.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("Frame");
    let size = nc.size();
    let w = size.map(|s| s.x).unwrap_or(800.0).max(1.0);
    let h = size.map(|s| s.y).unwrap_or(600.0).max(1.0);

    let fbox = FrameBox { x: *next_x, y: base_y, w: w.round(), h: h.round() };
    *next_x += w.round() + 120.0;

    let frame_id = match project.create_frame(page_id, origin, Some(name), fbox) {
        Ok(id) => id,
        Err(e) => {
            ctx.push_failed(&occ_guid(expansion, occ), name, "frame", &e.to_string());
            return None;
        }
    };

    let src_id = occ_guid(expansion, occ);
    let mut frame_styles: Vec<(String, Option<String>)> = Vec::new();
    let mut approx_reasons: Vec<String> = Vec::new();
    // Beryl's main component is a layer, never a frame: a top-level Figma component becomes a
    // frame holding one layer, the main, that carries all of the component's own styles.
    let is_symbol = nc.r#type() == Some(&NodeType::Symbol);

    // Frame root styles (fills, strokes, radius, effects, layout, overflow).
    frame_styles.push(("box-sizing".into(), Some("border-box".into())));
    frame_styles.push(("position".into(), Some("relative".into())));
    if nc.frame_mask_disabled() != Some(true) {
        frame_styles.push(("overflow".into(), Some("hidden".into())));
    }
    collect_layout_container_styles(nc, &mut frame_styles, &mut approx_reasons);
    collect_visual_styles(nc, &frame_id, true, &mut frame_styles, &mut approx_reasons, ctx);

    // Emit children HTML in a single batch.
    let parent_stack = nc.stack_mode().cloned().unwrap_or(StackMode::None);
    let mut html = String::new();
    let set = (nc.is_state_group() == Some(true)).then(|| (src_id.clone(), name.to_owned()));
    for child_occ in expansion.children_of(occ) {
        ctx.current_set.clone_from(&set);
        emit_occurrence(
            expansion,
            props,
            child_occ,
            &parent_stack,
            (w, h),
            &mut html,
            ctx,
        );
    }
    ctx.current_set = None;

    let status = if approx_reasons.is_empty() {
        ImportStatus::Exact
    } else {
        ImportStatus::Approximated
    };
    ctx.push_report(&frame_id, &src_id, name, "frame", status, &approx_reasons.join("; "));

    if is_symbol {
        let main_id = ctx.next_id();
        frame_styles.push(("width".into(), Some("100%".into())));
        frame_styles.push(("height".into(), Some("100%".into())));
        html = format!(
            "<div data-b-id=\"{main_id}\" data-b-name=\"{}\" style=\"{}\">{html}</div>",
            esc_attr(name),
            esc_attr(&join_styles(&frame_styles))
        );
        frame_styles = Vec::new();
        ctx.symbols.push(PlacedSymbol { guid: src_id.clone(), id: main_id, name: name.to_owned(), set: None });
    }

    let mut ops = Vec::new();
    if !frame_styles.is_empty() {
        ops.push(Op::SetStyles { id: frame_id.clone(), styles: Entries(frame_styles) });
    }
    if !html.trim().is_empty() {
        ops.push(Op::InsertHtml {
            parent: frame_id.clone(),
            html,
            position: Position::Last,
        });
    }
    // Apply any Figma Glass materials collected during subtree traversal.
    let mats = std::mem::take(&mut ctx.materials);
    for (nid, entries) in mats {
        ops.push(Op::SetMaterial { ids: vec![nid], material: Entries(entries) });
    }

    if !ops.is_empty()
        && let Err(e) = project.apply_ops(
            page_id,
            &OpsRequest { frame: frame_id.clone(), rev: None, ops, mutation_id: None },
            origin,
        )
    {
        ctx.warnings.push(format!("frame \"{name}\": {e}"));
    }

    Some(frame_id)
}

#[allow(clippy::too_many_arguments)]
fn place_loose_group(
    project: &mut Project,
    page_id: &str,
    origin: &str,
    expansion: &Expansion<'_>,
    props: &Properties<'_>,
    loose: &[(OccurrenceId, Rc<NodeChange>)],
    source: &str,
    next_x: &mut f64,
    base_y: f64,
    ctx: &mut MapCtx<'_>,
) -> Option<String> {
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for (_, nc) in loose {
        let (x, y) = nc.transform().map(|m| (m.m02, m.m12)).unwrap_or((0.0, 0.0));
        let (w, h) = nc.size().map(|s| (s.x, s.y)).unwrap_or((100.0, 100.0));
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_x = max_x.max(x + w);
        max_y = max_y.max(y + h);
    }
    let w = (max_x - min_x).max(64.0).round();
    let h = (max_y - min_y).max(64.0).round();
    let fbox = FrameBox { x: *next_x, y: base_y, w, h };
    *next_x += w + 120.0;

    let frame_name = source.trim_end_matches(".fig");
    let frame_id = project.create_frame(page_id, origin, Some(frame_name), fbox).ok()?;
    let mut html = String::new();
    for (occ, _) in loose {
        emit_occurrence(expansion, props, *occ, &StackMode::None, (w, h), &mut html, ctx);
    }
    let mut ops = vec![Op::SetStyles {
        id: frame_id.clone(),
        styles: Entries(vec![
            ("position".into(), Some("relative".into())),
            ("background".into(), Some("#ffffff".into())),
        ]),
    }];
    if !html.trim().is_empty() {
        ops.push(Op::InsertHtml { parent: frame_id.clone(), html, position: Position::Last });
    }
    let mats = std::mem::take(&mut ctx.materials);
    for (nid, entries) in mats {
        ops.push(Op::SetMaterial { ids: vec![nid], material: Entries(entries) });
    }
    let _ = project.apply_ops(
        page_id,
        &OpsRequest { frame: frame_id.clone(), rev: None, ops, mutation_id: None },
        origin,
    );
    Some(frame_id)
}

fn emit_occurrence(
    expansion: &Expansion<'_>,
    props: &Properties<'_>,
    occ: OccurrenceId,
    parent_stack: &StackMode,
    parent_size: (f64, f64),
    out: &mut String,
    ctx: &mut MapCtx<'_>,
) {
    let src_id = occ_guid(expansion, occ);
    // Only a direct child of a component set is one of its variants.
    let in_set = ctx.current_set.take();
    let nc = match props.of(occ) {
        Ok(n) => n,
        Err(e) => {
            ctx.push_failed(&src_id, "Layer", "unknown", &e.to_string());
            return;
        }
    };
    let name = nc
        .name()
        .map(|s| s.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("Layer");
    let ty = nc.r#type().cloned().unwrap_or(NodeType::None);
    let kind_str = format!("{ty:?}").to_ascii_lowercase();

    if matches!(ty, NodeType::Slice | NodeType::Variable | NodeType::VariableSet | NodeType::None) {
        return;
    }

    let node_id = ctx.next_id();
    let hidden = nc.visible() == Some(false);
    let mut styles: Vec<(String, Option<String>)> = Vec::new();
    let mut approx_reasons: Vec<String> = Vec::new();

    let (w, h) = nc.size().map(|s| (s.x, s.y)).unwrap_or((0.0, 0.0));
    let is_abs = *parent_stack == StackMode::None
        || nc.stack_positioning() == Some(&StackPositioning::Absolute);
    if is_abs && *parent_stack != StackMode::None {
        ctx.fixed.insert(node_id.clone());
    }

    // Placement inside parent (Flex/Grid flow vs Constraints in freeform frames).
    styles.push(("box-sizing".into(), Some("border-box".into())));
    if is_abs {
        collect_constraint_styles(&nc, parent_size, &mut styles);
    } else {
        collect_flow_child_styles(&nc, parent_stack, &mut styles);
    }

    // Rotation / flip from 2×3 affine transform matrix.
    if let Some(m) = nc.transform() {
        let angle = m.m10.atan2(m.m00).to_degrees();
        if angle.abs() > 0.05 {
            styles.push(("transform".into(), Some(format!("rotate({}deg)", fmt_num(angle)))));
            styles.push(("transform-origin".into(), Some("0 0".into())));
        }
    }

    // Vectors, lines, stars, polygons, booleans, masks → inline <svg>.
    let is_vector = matches!(
        ty,
        NodeType::Vector
            | NodeType::Star
            | NodeType::RegularPolygon
            | NodeType::Line
            | NodeType::BooleanOperation
    ) || (ty == NodeType::Ellipse && has_vector_geometry(&nc));

    if is_vector {
        if let Some(svg) = build_vector_svg(&nc, &node_id, name, hidden, &styles, ctx, &mut approx_reasons) {
            out.push_str(&svg);
            let status = if approx_reasons.is_empty() {
                ImportStatus::Exact
            } else {
                ImportStatus::Approximated
            };
            ctx.push_report(&node_id, &src_id, name, &kind_str, status, &approx_reasons.join("; "));
            return;
        }
        // Fallback for empty/degenerate vectors: render a styled div and report approximated.
        approx_reasons.push("no path data in the file; drawn as its bounding box".into());
    }

    // Text layers.
    if ty == NodeType::Text {
        let text_html = build_text_html(&nc, &node_id, name, hidden, &mut styles, &mut approx_reasons, ctx);
        out.push_str(&text_html);
        let status = if approx_reasons.is_empty() {
            ImportStatus::Exact
        } else {
            ImportStatus::Approximated
        };
        ctx.push_report(&node_id, &src_id, name, "text", status, &approx_reasons.join("; "));
        return;
    }

    // Ellipse without custom vector blob: clean 50% rounded div.
    if ty == NodeType::Ellipse {
        styles.push(("border-radius".into(), Some("9999px".into())));
    }

    // Linked to Beryl components once every frame is placed (`link_components`).
    match ty {
        NodeType::Symbol => ctx.symbols.push(PlacedSymbol { guid: src_id.clone(), id: node_id.clone(), name: name.to_owned(), set: in_set }),
        NodeType::Instance => {
            let of = nc.symbol_data().and_then(|d| d.symbol_id.as_ref()).map(|g| guid_string(g.packed()));
            ctx.instances.push((node_id.clone(), of.unwrap_or_default()));
        }
        _ => {}
    }

    // Container / Frame / Group / Instance / Rectangle / RoundedRectangle / Section / Symbol.
    let my_stack = nc.stack_mode().cloned().unwrap_or(StackMode::None);
    if matches!(
        ty,
        NodeType::Frame | NodeType::Instance | NodeType::Symbol | NodeType::Section
    ) {
        if nc.frame_mask_disabled() != Some(true) {
            styles.push(("overflow".into(), Some("hidden".into())));
        }
        collect_layout_container_styles(&nc, &mut styles, &mut approx_reasons);
    }

    // Ensure non-auto-layout containers establish a positioning context for their children.
    if my_stack == StackMode::None && expansion.occurrences[occ].first_child != OccurrenceId::NONE && !is_abs {
        styles.push(("position".into(), Some("relative".into())));
    }

    collect_visual_styles(&nc, &node_id, false, &mut styles, &mut approx_reasons, ctx);

    if nc.mask() == Some(true) {
        approx_reasons.push("mask layer approximated via overflow clip".into());
    }

    let status = if approx_reasons.is_empty() {
        ImportStatus::Exact
    } else {
        ImportStatus::Approximated
    };
    ctx.push_report(&node_id, &src_id, name, &kind_str, status, &approx_reasons.join("; "));

    let style_str = join_styles(&styles);
    out.push_str("<div data-b-id=\"");
    out.push_str(&node_id);
    out.push_str("\" data-b-name=\"");
    out.push_str(&esc_attr(name));
    out.push('"');
    if hidden {
        out.push_str(" data-b-hidden=\"\"");
    }
    if !style_str.is_empty() {
        out.push_str(" style=\"");
        out.push_str(&esc_attr(&style_str));
        out.push('"');
    }
    out.push('>');

    let set = (nc.is_state_group() == Some(true)).then(|| (src_id.clone(), name.to_owned()));
    for child_occ in expansion.children_of(occ) {
        ctx.current_set.clone_from(&set);
        emit_occurrence(expansion, props, child_occ, &my_stack, (w, h), out, ctx);
    }
    ctx.current_set = None;

    out.push_str("</div>");
}

fn collect_layout_container_styles(
    nc: &NodeChange,
    styles: &mut Vec<(String, Option<String>)>,
    approx: &mut Vec<String>,
) {
    let mode = nc.stack_mode().cloned().unwrap_or(StackMode::None);
    match mode {
        StackMode::Horizontal | StackMode::Vertical => {
            styles.push(("display".into(), Some("flex".into())));
            styles.push((
                "flex-direction".into(),
                Some(if mode == StackMode::Horizontal { "row" } else { "column" }.into()),
            ));
            if let Some(gap) = nc.stack_spacing().filter(|g| *g != 0.0) {
                styles.push(("gap".into(), Some(format!("{}px", fmt_num(gap)))));
            }
            if nc.stack_wrap() == Some(&StackWrap::Wrap) {
                styles.push(("flex-wrap".into(), Some("wrap".into())));
                if let Some(cgap) = nc.stack_counter_spacing().filter(|g| *g != 0.0) {
                    let prop = if mode == StackMode::Horizontal { "row-gap" } else { "column-gap" };
                    styles.push((prop.into(), Some(format!("{}px", fmt_num(cgap)))));
                }
            }
            // Padding (Figma stores top=stack_vertical_padding, left=stack_horizontal_padding, plus right/bottom).
            let pt = nc.stack_vertical_padding().or_else(|| nc.stack_padding()).unwrap_or(0.0);
            let pl = nc.stack_horizontal_padding().or_else(|| nc.stack_padding()).unwrap_or(0.0);
            let pr = nc.stack_padding_right().unwrap_or(pl);
            let pb = nc.stack_padding_bottom().unwrap_or(pt);
            if pt != 0.0 || pr != 0.0 || pb != 0.0 || pl != 0.0 {
                styles.push((
                    "padding".into(),
                    Some(format!("{}px {}px {}px {}px", fmt_num(pt), fmt_num(pr), fmt_num(pb), fmt_num(pl))),
                ));
            }
            // Primary axis justify
            if let Some(j) = nc.stack_primary_align_items().or_else(|| nc.stack_justify()) {
                let v = match j {
                    StackJustify::Min => "flex-start",
                    StackJustify::Center => "center",
                    StackJustify::Max => "flex-end",
                    StackJustify::SpaceBetween => "space-between",
                    StackJustify::SpaceAround => "space-around",
                    StackJustify::SpaceEvenly | StackJustify::SpaceEvenlyCss => "space-evenly",
                    StackJustify::Unlisted(_) => "flex-start",
                };
                styles.push(("justify-content".into(), Some(v.into())));
            }
            // Counter axis align
            if let Some(a) = nc.stack_counter_align_items().or_else(|| nc.stack_align()) {
                let v = match a {
                    StackAlign::Min => "flex-start",
                    StackAlign::Center => "center",
                    StackAlign::Max => "flex-end",
                    StackAlign::Baseline => "baseline",
                    StackAlign::Unlisted(_) => "flex-start",
                };
                styles.push(("align-items".into(), Some(v.into())));
            }
        }
        StackMode::Grid => {
            styles.push(("display".into(), Some("grid".into())));
            let cols = nc
                .grid_columns()
                .and_then(|m| m.entries.as_ref())
                .map(|e| e.len())
                .unwrap_or(0);
            let rows = nc
                .grid_rows()
                .and_then(|m| m.entries.as_ref())
                .map(|e| e.len())
                .unwrap_or(0);
            if cols > 0 {
                styles.push(("grid-template-columns".into(), Some(format!("repeat({cols}, minmax(0, 1fr))"))));
            }
            if rows > 0 {
                styles.push(("grid-template-rows".into(), Some(format!("repeat({rows}, auto)"))));
            }
            if let Some(rg) = nc.grid_row_gap().filter(|g| *g != 0.0) {
                styles.push(("row-gap".into(), Some(format!("{}px", fmt_num(rg)))));
            }
            if let Some(cg) = nc.grid_column_gap().filter(|g| *g != 0.0) {
                styles.push(("column-gap".into(), Some(format!("{}px", fmt_num(cg)))));
            }
            let pt = nc.stack_vertical_padding().unwrap_or(0.0);
            let pl = nc.stack_horizontal_padding().unwrap_or(0.0);
            let pr = nc.stack_padding_right().unwrap_or(pl);
            let pb = nc.stack_padding_bottom().unwrap_or(pt);
            if pt != 0.0 || pr != 0.0 || pb != 0.0 || pl != 0.0 {
                styles.push((
                    "padding".into(),
                    Some(format!("{}px {}px {}px {}px", fmt_num(pt), fmt_num(pr), fmt_num(pb), fmt_num(pl))),
                ));
            }
            if cols == 0 && rows == 0 {
                approx.push("grid tracks defaulted to auto".into());
            }
        }
        _ => {}
    }
}

/// Whether a node hugs its content across (width, height). A frame's primary and counter axes
/// follow its own stack direction, not its parent's. Figma writes the primary sizing only when
/// it is fixed (hug is the default) and the counter sizing only when it hugs (fixed is the default).
fn hugs(nc: &NodeChange) -> (bool, bool) {
    let is_hug = |s: Option<&StackSize>| matches!(s, Some(StackSize::ResizeToFit | StackSize::ResizeToFitWithImplicitSize));
    let own = nc.stack_mode();
    let stacked = matches!(own, Some(StackMode::Horizontal | StackMode::Vertical));
    let primary = if stacked { nc.stack_primary_sizing().is_none_or(|s| is_hug(Some(s))) } else { false };
    let counter = stacked && is_hug(nc.stack_counter_sizing());
    let (w, h) = if own == Some(&StackMode::Horizontal) { (primary, counter) } else { (counter, primary) };
    (w || is_hug(nc.stack_width()), h || is_hug(nc.stack_height()))
}

fn collect_flow_child_styles(
    nc: &NodeChange,
    parent_stack: &StackMode,
    styles: &mut Vec<(String, Option<String>)>,
) {
    let (w, h) = nc.size().map(|s| (s.x, s.y)).unwrap_or((0.0, 0.0));
    let grow = nc.stack_child_primary_grow().unwrap_or(0.0) > 0.0;
    let align_self = nc.stack_child_align_self().cloned();
    let is_row = *parent_stack == StackMode::Horizontal;
    let (hug_w, hug_h) = hugs(nc);

    if grow {
        styles.push(("flex".into(), Some("1 1 0".into())));
        styles.push(("min-width".into(), Some("0".into())));
    } else {
        styles.push(("flex-shrink".into(), Some("0".into())));
    }

    if let Some(ref a) = align_self {
        match a {
            StackCounterAlign::Stretch => styles.push(("align-self".into(), Some("stretch".into()))),
            StackCounterAlign::Center => styles.push(("align-self".into(), Some("center".into()))),
            StackCounterAlign::Min => styles.push(("align-self".into(), Some("flex-start".into()))),
            StackCounterAlign::Max => styles.push(("align-self".into(), Some("flex-end".into()))),
            StackCounterAlign::Baseline => styles.push(("align-self".into(), Some("baseline".into()))),
            _ => {}
        }
    }

    let stretch = align_self == Some(StackCounterAlign::Stretch);
    if is_row {
        if !grow && !hug_w && w > 0.0 {
            styles.push(("width".into(), Some(format!("{}px", fmt_num(w)))));
        }
        if !stretch && !hug_h && h > 0.0 {
            styles.push(("height".into(), Some(format!("{}px", fmt_num(h)))));
        }
    } else {
        if !stretch && !hug_w && w > 0.0 {
            styles.push(("width".into(), Some(format!("{}px", fmt_num(w)))));
        }
        if !grow && !hug_h && h > 0.0 {
            styles.push(("height".into(), Some(format!("{}px", fmt_num(h)))));
        }
    }

    if let Some(min) = nc.min_size().and_then(|v| v.value.as_ref()) {
        if min.x > 0.0 {
            styles.push(("min-width".into(), Some(format!("{}px", fmt_num(min.x)))));
        }
        if min.y > 0.0 {
            styles.push(("min-height".into(), Some(format!("{}px", fmt_num(min.y)))));
        }
    }
    if let Some(max) = nc.max_size().and_then(|v| v.value.as_ref()) {
        if max.x > 0.0 {
            styles.push(("max-width".into(), Some(format!("{}px", fmt_num(max.x)))));
        }
        if max.y > 0.0 {
            styles.push(("max-height".into(), Some(format!("{}px", fmt_num(max.y)))));
        }
    }
}

fn collect_constraint_styles(
    nc: &NodeChange,
    (pw, ph): (f64, f64),
    styles: &mut Vec<(String, Option<String>)>,
) {
    let (x, y) = nc.transform().map(|m| (m.m02, m.m12)).unwrap_or((0.0, 0.0));
    let (w, h) = nc.size().map(|s| (s.x, s.y)).unwrap_or((0.0, 0.0));
    let hc = nc.horizontal_constraint().cloned().unwrap_or(ConstraintType::Min);
    let vc = nc.vertical_constraint().cloned().unwrap_or(ConstraintType::Min);

    styles.push(("position".into(), Some("absolute".into())));

    match hc {
        ConstraintType::Max if pw > 0.0 => {
            styles.push(("right".into(), Some(format!("{}px", fmt_num(pw - (x + w))))));
            if w > 0.0 {
                styles.push(("width".into(), Some(format!("{}px", fmt_num(w)))));
            }
        }
        ConstraintType::Stretch if pw > 0.0 => {
            styles.push(("left".into(), Some(format!("{}px", fmt_num(x)))));
            styles.push(("right".into(), Some(format!("{}px", fmt_num(pw - (x + w))))));
        }
        ConstraintType::Scale if pw > 0.0 => {
            styles.push(("left".into(), Some(format!("{}%", fmt_num((x / pw) * 100.0)))));
            styles.push(("width".into(), Some(format!("{}%", fmt_num((w / pw) * 100.0)))));
        }
        _ => {
            styles.push(("left".into(), Some(format!("{}px", fmt_num(x)))));
            if w > 0.0 {
                styles.push(("width".into(), Some(format!("{}px", fmt_num(w)))));
            }
        }
    }

    match vc {
        ConstraintType::Max if ph > 0.0 => {
            styles.push(("bottom".into(), Some(format!("{}px", fmt_num(ph - (y + h))))));
            if h > 0.0 {
                styles.push(("height".into(), Some(format!("{}px", fmt_num(h)))));
            }
        }
        ConstraintType::Stretch if ph > 0.0 => {
            styles.push(("top".into(), Some(format!("{}px", fmt_num(y)))));
            styles.push(("bottom".into(), Some(format!("{}px", fmt_num(ph - (y + h))))));
        }
        ConstraintType::Scale if ph > 0.0 => {
            styles.push(("top".into(), Some(format!("{}%", fmt_num((y / ph) * 100.0)))));
            styles.push(("height".into(), Some(format!("{}%", fmt_num((h / ph) * 100.0)))));
        }
        _ => {
            styles.push(("top".into(), Some(format!("{}px", fmt_num(y)))));
            if h > 0.0 {
                styles.push(("height".into(), Some(format!("{}px", fmt_num(h)))));
            }
        }
    }
}

fn collect_visual_styles(
    nc: &NodeChange,
    node_id: &str,
    _is_frame: bool,
    styles: &mut Vec<(String, Option<String>)>,
    approx: &mut Vec<String>,
    ctx: &mut MapCtx<'_>,
) {
    // Opacity
    if let Some(op) = nc.opacity()
        && (op - 1.0).abs() > 1e-3
    {
        styles.push(("opacity".into(), Some(fmt_num(op.clamp(0.0, 1.0)))));
    }

    // Blend mode
    if let Some(bm) = nc.blend_mode()
        && let Some(css_bm) = map_blend_mode(bm.clone())
    {
        styles.push(("mix-blend-mode".into(), Some(css_bm.into())));
    }

    // Fills (stacked top-most first in CSS; Figma stores bottom-to-top so we reverse).
    if let Some(paints) = nc.fill_paints() {
        let visible: Vec<&Paint> = paints.iter().filter(|p| p.visible != Some(false)).collect();
        if visible.len() == 1 && visible[0].r#type == Some(PaintType::Solid) {
            if let Some(c) = &visible[0].color {
                styles.push(("background-color".into(), Some(ctx.paint_color(visible[0], c))));
            }
        } else if !visible.is_empty() {
            let mut layers = Vec::new();
            let mut image_size = None::<&'static str>;
            let mut image_repeat = None::<&'static str>;
            for p in visible.iter().rev() {
                if let Some(layer) = paint_to_css_bg(p, ctx, approx, &mut image_size, &mut image_repeat) {
                    layers.push(layer);
                }
            }
            if !layers.is_empty() {
                styles.push(("background".into(), Some(layers.join(", "))));
                if let Some(sz) = image_size {
                    styles.push(("background-size".into(), Some(sz.into())));
                    styles.push(("background-position".into(), Some("center".into())));
                }
                if let Some(rep) = image_repeat {
                    styles.push(("background-repeat".into(), Some(rep.into())));
                }
            }
        }
    }

    // Corner radius + smoothing
    if nc.rectangle_corner_radii_independent() == Some(true) {
        let tl = nc.rectangle_top_left_corner_radius().unwrap_or(0.0);
        let tr = nc.rectangle_top_right_corner_radius().unwrap_or(0.0);
        let br = nc.rectangle_bottom_right_corner_radius().unwrap_or(0.0);
        let bl = nc.rectangle_bottom_left_corner_radius().unwrap_or(0.0);
        if tl > 0.0 || tr > 0.0 || br > 0.0 || bl > 0.0 {
            styles.push((
                "border-radius".into(),
                Some(format!("{}px {}px {}px {}px", fmt_num(tl), fmt_num(tr), fmt_num(br), fmt_num(bl))),
            ));
        }
    } else if let Some(r) = nc.corner_radius().filter(|r| *r > 0.0) {
        styles.push(("border-radius".into(), Some(format!("{}px", fmt_num(r)))));
    }
    if let Some(sm) = nc.corner_smoothing().filter(|s| *s > 0.25) {
        // Superellipse approximation note; CSS border-radius stays editable.
        let _ = sm;
        approx.push("corner smoothing approximated with standard border-radius".into());
    }

    // Strokes
    let mut shadows: Vec<String> = Vec::new();
    if let Some(strokes) = nc.stroke_paints()
        && let Some(p) = strokes.iter().find(|p| p.visible != Some(false))
        && p.r#type == Some(PaintType::Solid)
        && let Some(c) = &p.color
    {
        let col = ctx.paint_color(p, c);
        let dashed = nc.dash_pattern().is_some_and(|d| !d.is_empty());
        let line_style = if dashed { "dashed" } else { "solid" };
        let align = nc.stroke_align().cloned().unwrap_or(StrokeAlign::Inside);

        if nc.border_stroke_weights_independent() == Some(true) {
            let sides = [
                ("border-top", nc.border_top_weight(), nc.border_top_hidden()),
                ("border-right", nc.border_right_weight(), nc.border_right_hidden()),
                ("border-bottom", nc.border_bottom_weight(), nc.border_bottom_hidden()),
                ("border-left", nc.border_left_weight(), nc.border_left_hidden()),
            ];
            for (prop, w, hidden) in sides {
                if hidden == Some(true) {
                    continue;
                }
                if let Some(w) = w.filter(|v| *v > 0.0) {
                    styles.push((prop.into(), Some(format!("{}px {line_style} {col}", fmt_num(w)))));
                }
            }
        } else if let Some(w) = nc.stroke_weight().filter(|w| *w > 0.0) {
            match align {
                StrokeAlign::Inside => {
                    styles.push(("border".into(), Some(format!("{}px {line_style} {col}", fmt_num(w)))));
                }
                StrokeAlign::Outside => {
                    styles.push(("outline".into(), Some(format!("{}px {line_style} {col}", fmt_num(w)))));
                }
                StrokeAlign::Center | StrokeAlign::Offset | StrokeAlign::Unlisted(_) => {
                    styles.push(("border".into(), Some(format!("{}px {line_style} {col}", fmt_num(w)))));
                }
            }
        }
    }

    // Effects: drop shadows, inner shadows, blurs, and Figma Glass → Beryl liquid glass!
    let mut filters: Vec<String> = Vec::new();
    let mut backdrop_filters: Vec<String> = Vec::new();
    if let Some(effects) = nc.effects() {
        for eff in effects.iter().filter(|e| e.visible != Some(false)) {
            apply_effect(eff, node_id, &mut shadows, &mut filters, &mut backdrop_filters, approx, ctx);
        }
    }
    if !shadows.is_empty() {
        styles.push(("box-shadow".into(), Some(shadows.join(", "))));
    }
    if !filters.is_empty() {
        styles.push(("filter".into(), Some(filters.join(" "))));
    }
    if !backdrop_filters.is_empty() {
        styles.push(("backdrop-filter".into(), Some(backdrop_filters.join(" "))));
    }
}

fn apply_effect(
    eff: &Effect,
    node_id: &str,
    shadows: &mut Vec<String>,
    filters: &mut Vec<String>,
    backdrop: &mut Vec<String>,
    approx: &mut Vec<String>,
    ctx: &mut MapCtx<'_>,
) {
    match &eff.r#type {
        Some(EffectType::DropShadow) => {
            let x = eff.offset.as_ref().map(|v| v.x).unwrap_or(0.0);
            let y = eff.offset.as_ref().map(|v| v.y).unwrap_or(0.0);
            let r = eff.radius.unwrap_or(0.0);
            let sp = eff.spread.unwrap_or(0.0);
            let col = eff.color.as_ref().map(|c| fmt_color(c, 1.0)).unwrap_or_else(|| "rgba(0,0,0,0.25)".into());
            shadows.push(format!("{}px {}px {}px {}px {col}", fmt_num(x), fmt_num(y), fmt_num(r), fmt_num(sp)));
        }
        Some(EffectType::InnerShadow) => {
            let x = eff.offset.as_ref().map(|v| v.x).unwrap_or(0.0);
            let y = eff.offset.as_ref().map(|v| v.y).unwrap_or(0.0);
            let r = eff.radius.unwrap_or(0.0);
            let sp = eff.spread.unwrap_or(0.0);
            let col = eff.color.as_ref().map(|c| fmt_color(c, 1.0)).unwrap_or_else(|| "rgba(0,0,0,0.25)".into());
            shadows.push(format!("inset {}px {}px {}px {}px {col}", fmt_num(x), fmt_num(y), fmt_num(r), fmt_num(sp)));
        }
        Some(EffectType::ForegroundBlur) => {
            let r = eff.radius.unwrap_or(0.0) / 2.0;
            if r > 0.0 {
                filters.push(format!("blur({}px)", fmt_num(r)));
            }
        }
        Some(EffectType::BackgroundBlur) => {
            let r = eff.radius.unwrap_or(0.0) / 2.0;
            if r > 0.0 {
                backdrop.push(format!("blur({}px)", fmt_num(r)));
            }
        }
        Some(EffectType::Glass) => {
            // Map Figma Liquid Glass directly into Beryl's liquid-glass material (D-165)!
            let mut m = vec![("kind".into(), Some("glass".into()))];
            if let Some(blur) = eff.radius {
                m.push(("blur".into(), Some(fmt_num((blur / 2.0).clamp(0.0, 48.0)))));
            }
            if let Some(refr) = eff.refraction_intensity {
                m.push(("refraction".into(), Some(fmt_num(refr.clamp(0.0, 2.0)))));
            }
            if let Some(bevel) = eff.bevel_size {
                m.push(("bevel".into(), Some(fmt_num(bevel.clamp(1.0, 40.0)))));
            }
            if let Some(spec) = eff.specular_intensity {
                m.push(("rim".into(), Some(fmt_num(spec.clamp(0.0, 1.0)))));
            }
            if let Some(ca) = eff.chromatic_aberration {
                m.push(("dispersion".into(), Some(fmt_num(ca.clamp(0.0, 1.0)))));
            }
            ctx.materials.push((node_id.to_owned(), m));
        }
        Some(other) => {
            approx.push(format!("effect {other:?} not mapped"));
        }
        None => {}
    }
}

fn paint_to_css_bg(
    p: &Paint,
    ctx: &mut MapCtx<'_>,
    approx: &mut Vec<String>,
    image_size: &mut Option<&'static str>,
    image_repeat: &mut Option<&'static str>,
) -> Option<String> {
    let opacity = p.opacity.unwrap_or(1.0);
    match p.r#type.as_ref()? {
        PaintType::Solid => {
            let col = fmt_color(p.color.as_ref()?, opacity);
            Some(format!("linear-gradient({col}, {col})"))
        }
        PaintType::GradientLinear => {
            let stops = fmt_stops(p.stops.as_deref()?, opacity);
            let deg = linear_angle_deg(p.transform.as_ref());
            Some(format!("linear-gradient({}deg, {stops})", fmt_num(deg)))
        }
        PaintType::GradientRadial => {
            let stops = fmt_stops(p.stops.as_deref()?, opacity);
            Some(format!("radial-gradient(circle, {stops})"))
        }
        PaintType::GradientAngular => {
            let stops = fmt_stops(p.stops.as_deref()?, opacity);
            let deg = linear_angle_deg(p.transform.as_ref());
            Some(format!("conic-gradient(from {}deg, {stops})", fmt_num(deg)))
        }
        PaintType::GradientDiamond => {
            let stops = fmt_stops(p.stops.as_deref()?, opacity);
            approx.push("diamond gradient approximated as radial gradient".into());
            Some(format!("radial-gradient(closest-side, {stops})"))
        }
        PaintType::Image => {
            let Some(url) = ctx.resolve_image(p) else {
                approx.push("image fill bytes not embedded in file".into());
                return None;
            };
            match p.image_scale_mode.as_ref().unwrap_or(&ImageScaleMode::Fill) {
                ImageScaleMode::Fill => {
                    *image_size = Some("cover");
                    *image_repeat = Some("no-repeat");
                }
                ImageScaleMode::Fit => {
                    *image_size = Some("contain");
                    *image_repeat = Some("no-repeat");
                }
                ImageScaleMode::Tile => {
                    *image_repeat = Some("repeat");
                }
                ImageScaleMode::Stretch | ImageScaleMode::Unlisted(_) => {
                    *image_size = Some("100% 100%");
                    *image_repeat = Some("no-repeat");
                }
            }
            Some(format!("url(\"{url}\")"))
        }
        other => {
            approx.push(format!("fill {other:?} not mapped"));
            None
        }
    }
}

/// Converts Figma's normalized gradient transform matrix into a CSS `linear-gradient` angle.
fn linear_angle_deg(m: Option<&Matrix>) -> f64 {
    let Some(m) = m else { return 180.0 };
    // Figma's gradient space maps (0,0.5) → (1,0.5) via inverse of `m`.
    let det = m.m00 * m.m11 - m.m01 * m.m10;
    if det.abs() < 1e-6 {
        return 180.0;
    }
    let dx = m.m11 / det;
    let dy = -m.m10 / det;
    let rad = dy.atan2(dx);
    let deg = rad.to_degrees() + 90.0;
    ((deg % 360.0) + 360.0) % 360.0
}

fn fmt_stops(stops: &[open_pencil_fig::model::ColorStop], opacity: f64) -> String {
    stops
        .iter()
        .map(|s| format!("{} {}%", fmt_color(&s.color, opacity), fmt_num(s.position * 100.0)))
        .collect::<Vec<_>>()
        .join(", ")
}

fn build_text_html(
    nc: &NodeChange,
    node_id: &str,
    name: &str,
    hidden: bool,
    styles: &mut Vec<(String, Option<String>)>,
    approx: &mut Vec<String>,
    ctx: &mut MapCtx<'_>,
) -> String {
    styles.push(("margin".into(), Some("0".into())));
    styles.push(("white-space".into(), Some("pre-wrap".into())));

    // Text fill colour (from fillPaints).
    if let Some(paints) = nc.fill_paints()
        && let Some(p) = paints.iter().find(|p| p.visible != Some(false))
    {
        if p.r#type == Some(PaintType::Solid)
            && let Some(c) = &p.color
        {
            styles.push(("color".into(), Some(ctx.paint_color(p, c))));
        } else if matches!(p.r#type, Some(PaintType::GradientLinear | PaintType::GradientRadial)) {
            let mut dummy_sz = None;
            let mut dummy_rep = None;
            if let Some(bg) = paint_to_css_bg(p, ctx, approx, &mut dummy_sz, &mut dummy_rep) {
                styles.push(("background".into(), Some(bg)));
                styles.push(("-webkit-background-clip".into(), Some("text".into())));
                styles.push(("color".into(), Some("transparent".into())));
            }
        }
    }

    if let Some(op) = nc.opacity()
        && (op - 1.0).abs() > 1e-3
    {
        styles.push(("opacity".into(), Some(fmt_num(op.clamp(0.0, 1.0)))));
    }

    let base_size = nc.font_size().unwrap_or(14.0);
    styles.push(("font-size".into(), Some(format!("{}px", fmt_num(base_size)))));

    if let Some(fnm) = nc.font_name() {
        ctx.record_font(&fnm.family, node_id);
        styles.push(("font-family".into(), Some(font_stack(&fnm.family))));
        styles.push(("font-weight".into(), Some(style_to_weight(&fnm.style).to_string())));
        if fnm.style.to_ascii_lowercase().contains("italic") {
            styles.push(("font-style".into(), Some("italic".into())));
        }
    }
    if let Some(lh) = nc.line_height().and_then(|n| fmt_line_height(n, base_size)) {
        styles.push(("line-height".into(), Some(lh)));
    }
    if let Some(ls) = nc.letter_spacing().and_then(fmt_letter_spacing) {
        styles.push(("letter-spacing".into(), Some(ls)));
    }
    if let Some(align) = nc.text_align_horizontal() {
        let v = match align {
            TextAlignHorizontal::Left => "left",
            TextAlignHorizontal::Center => "center",
            TextAlignHorizontal::Right => "right",
            TextAlignHorizontal::Justified => "justify",
            TextAlignHorizontal::Unlisted(_) => "left",
        };
        styles.push(("text-align".into(), Some(v.into())));
    }
    if let Some(va) = nc.text_align_vertical()
        && *va != TextAlignVertical::Top
    {
        styles.push(("display".into(), Some("flex".into())));
        styles.push(("flex-direction".into(), Some("column".into())));
        styles.push((
            "justify-content".into(),
            Some(if *va == TextAlignVertical::Center { "center" } else { "flex-end" }.into()),
        ));
    }
    if let Some(tc) = nc.text_case() {
        match tc {
            TextCase::Upper => styles.push(("text-transform".into(), Some("uppercase".into()))),
            TextCase::Lower => styles.push(("text-transform".into(), Some("lowercase".into()))),
            TextCase::Title => styles.push(("text-transform".into(), Some("capitalize".into()))),
            TextCase::SmallCaps | TextCase::SmallCapsForced => {
                styles.push(("font-variant-caps".into(), Some("small-caps".into())));
            }
            _ => {}
        }
    }
    if let Some(td) = nc.text_decoration() {
        match td {
            TextDecoration::Underline => styles.push(("text-decoration".into(), Some("underline".into()))),
            TextDecoration::Strikethrough => styles.push(("text-decoration".into(), Some("line-through".into()))),
            _ => {}
        }
    }
    if nc.text_truncation() == Some(&TextTruncation::Ending) {
        styles.push(("overflow".into(), Some("hidden".into())));
        styles.push(("text-overflow".into(), Some("ellipsis".into())));
        if let Some(lines) = nc.max_lines().filter(|l| *l > 0) {
            styles.push(("display".into(), Some("-webkit-box".into())));
            styles.push(("-webkit-line-clamp".into(), Some(lines.to_string())));
            styles.push(("-webkit-box-orient".into(), Some("vertical".into())));
        }
    }
    if nc.text_auto_resize() == Some(&TextAutoResize::WidthAndHeight) {
        styles.retain(|(k, _)| k != "width" && k != "height");
    } else if nc.text_auto_resize() == Some(&TextAutoResize::Height) {
        styles.retain(|(k, _)| k != "height");
    }

    // Build inner text with mixed-style runs when `characterStyleIDs` + `styleOverrideTable` exist.
    let chars = nc
        .text_data()
        .and_then(|t| t.characters.as_deref())
        .unwrap_or("");
    let inner = build_rich_text_inner(nc, node_id, chars, base_size, ctx);

    let style_str = join_styles(styles);
    let mut out = String::new();
    out.push_str("<p data-b-id=\"");
    out.push_str(node_id);
    out.push_str("\" data-b-name=\"");
    out.push_str(&esc_attr(name));
    out.push('"');
    if hidden {
        out.push_str(" data-b-hidden=\"\"");
    }
    if !style_str.is_empty() {
        out.push_str(" style=\"");
        out.push_str(&esc_attr(&style_str));
        out.push('"');
    }
    out.push('>');
    out.push_str(&inner);
    out.push_str("</p>");
    out
}

fn build_rich_text_inner(
    nc: &NodeChange,
    node_id: &str,
    chars: &str,
    base_size: f64,
    ctx: &mut MapCtx<'_>,
) -> String {
    let Some(td) = nc.text_data() else {
        return esc_text(chars);
    };
    let Some(ids) = td.character_style_ids.as_ref().filter(|v| !v.is_empty()) else {
        return esc_text(chars);
    };
    let Some(table) = td.style_override_table.as_ref().filter(|t| !t.is_empty()) else {
        return esc_text(chars);
    };
    let mut by_id: HashMap<u32, &NodeChange> = HashMap::new();
    for ov in table {
        if let Some(sid) = ov.style_id() {
            by_id.insert(sid, ov);
        }
    }
    if by_id.is_empty() {
        return esc_text(chars);
    }

    let mut out = String::new();
    let char_vec: Vec<char> = chars.chars().collect();
    let mut start = 0usize;
    while start < char_vec.len() {
        let sid = *ids.get(start).unwrap_or(&0);
        let mut end = start + 1;
        while end < char_vec.len() && *ids.get(end).unwrap_or(&0) == sid {
            end += 1;
        }
        let slice: String = char_vec[start..end].iter().collect();
        if sid != 0
            && let Some(ov) = by_id.get(&sid)
        {
            let mut rs: Vec<(String, Option<String>)> = Vec::new();
            if let Some(sz) = ov.font_size() {
                rs.push(("font-size".into(), Some(format!("{}px", fmt_num(sz)))));
            }
            if let Some(fnm) = ov.font_name() {
                ctx.record_font(&fnm.family, node_id);
                rs.push(("font-family".into(), Some(font_stack(&fnm.family))));
                rs.push(("font-weight".into(), Some(style_to_weight(&fnm.style).to_string())));
                if fnm.style.to_ascii_lowercase().contains("italic") {
                    rs.push(("font-style".into(), Some("italic".into())));
                }
            }
            if let Some(lh) = ov.line_height().and_then(|n| fmt_line_height(n, ov.font_size().unwrap_or(base_size))) {
                rs.push(("line-height".into(), Some(lh)));
            }
            if let Some(paints) = ov.fill_paints()
                && let Some(p) = paints.iter().find(|p| p.visible != Some(false) && p.r#type == Some(PaintType::Solid))
                && let Some(c) = &p.color
            {
                rs.push(("color".into(), Some(ctx.paint_color(p, c))));
            }
            if let Some(td) = ov.text_decoration() {
                match td {
                    TextDecoration::Underline => rs.push(("text-decoration".into(), Some("underline".into()))),
                    TextDecoration::Strikethrough => rs.push(("text-decoration".into(), Some("line-through".into()))),
                    _ => {}
                }
            }
            let st = join_styles(&rs);
            if st.is_empty() {
                out.push_str(&esc_text(&slice));
            } else {
                out.push_str("<span style=\"");
                out.push_str(&esc_attr(&st));
                out.push_str("\">");
                out.push_str(&esc_text(&slice));
                out.push_str("</span>");
            }
        } else {
            out.push_str(&esc_text(&slice));
        }
        start = end;
    }
    out
}

fn has_vector_geometry(nc: &NodeChange) -> bool {
    nc.fill_geometry().is_some_and(|g| !g.is_empty())
        || nc.stroke_geometry().is_some_and(|g| !g.is_empty())
}

fn build_vector_svg(
    nc: &NodeChange,
    node_id: &str,
    name: &str,
    hidden: bool,
    base_styles: &[(String, Option<String>)],
    ctx: &MapCtx<'_>,
    approx: &mut Vec<String>,
) -> Option<String> {
    let (w, h) = nc.size().map(|s| (s.x.max(1.0), s.y.max(1.0))).unwrap_or((24.0, 24.0));
    let mut paths = String::new();

    // Fill colour for vector paths.
    let fill_color = nc
        .fill_paints()
        .and_then(|ps| ps.iter().find(|p| p.visible != Some(false)))
        .and_then(|p| match p.r#type {
            Some(PaintType::Solid) => p.color.as_ref().map(|c| ctx.paint_color(p, c)),
            Some(_) => {
                approx.push("gradient vector fill approximated with first stop".into());
                p.stops.as_deref().and_then(|s| s.first()).map(|s| fmt_color(&s.color, p.opacity.unwrap_or(1.0)))
            }
            None => None,
        })
        .unwrap_or_else(|| "none".into());

    let stroke_color = nc
        .stroke_paints()
        .and_then(|ps| ps.iter().find(|p| p.visible != Some(false)))
        .and_then(|p| p.color.as_ref().map(|c| ctx.paint_color(p, c)));

    if let Some(geom) = nc.fill_geometry() {
        for p in geom {
            if let Some(idx) = p.commands_blob
                && let Some(blob) = ctx.blobs.get(idx as usize)
                && let Some(d) = decode_commands_blob(blob)
            {
                let rule = if p.winding_rule == Some(WindingRule::Odd) { " fill-rule=\"evenodd\"" } else { "" };
                paths.push_str(&format!("<path d=\"{}\" fill=\"{}\"{rule}/>", esc_attr(&d), esc_attr(&fill_color)));
            }
        }
    }

    if let Some(geom) = nc.stroke_geometry() {
        let sc = stroke_color.as_deref().unwrap_or(&fill_color);
        for p in geom {
            if let Some(idx) = p.commands_blob
                && let Some(blob) = ctx.blobs.get(idx as usize)
                && let Some(d) = decode_commands_blob(blob)
            {
                paths.push_str(&format!("<path d=\"{}\" fill=\"{}\"/>", esc_attr(&d), esc_attr(sc)));
            }
        }
    }

    // Fallback primitive SVG for Line / Ellipse without blobs.
    if paths.is_empty() {
        match nc.r#type() {
            Some(NodeType::Line) => {
                let sc = stroke_color.as_deref().unwrap_or("#111315");
                let sw = nc.stroke_weight().unwrap_or(1.0);
                paths.push_str(&format!(
                    "<line x1=\"0\" y1=\"0\" x2=\"{}\" y2=\"0\" stroke=\"{}\" stroke-width=\"{}\"/>",
                    fmt_num(w),
                    esc_attr(sc),
                    fmt_num(sw)
                ));
            }
            Some(NodeType::Ellipse) => {
                paths.push_str(&format!(
                    "<ellipse cx=\"{}\" cy=\"{}\" rx=\"{}\" ry=\"{}\" fill=\"{}\"/>",
                    fmt_num(w / 2.0),
                    fmt_num(h / 2.0),
                    fmt_num(w / 2.0),
                    fmt_num(h / 2.0),
                    esc_attr(&fill_color)
                ));
            }
            _ => return None,
        }
    }

    let mut st = base_styles.to_vec();
    if let Some(op) = nc.opacity()
        && (op - 1.0).abs() > 1e-3
    {
        st.push(("opacity".into(), Some(fmt_num(op.clamp(0.0, 1.0)))));
    }
    let style_str = join_styles(&st);

    let mut svg = String::new();
    svg.push_str(&format!(
        "<svg data-b-id=\"{node_id}\" data-b-name=\"{}\" viewBox=\"0 0 {} {}\" width=\"{}\" height=\"{}\"",
        esc_attr(name),
        fmt_num(w),
        fmt_num(h),
        fmt_num(w),
        fmt_num(h),
    ));
    if hidden {
        svg.push_str(" data-b-hidden=\"\"");
    }
    if !style_str.is_empty() {
        svg.push_str(" style=\"");
        svg.push_str(&esc_attr(&style_str));
        svg.push('"');
    }
    svg.push('>');
    svg.push_str(&paths);
    svg.push_str("</svg>");
    Some(svg)
}

fn fmt_color(c: &Color, paint_opacity: f64) -> String {
    let r = (c.r.clamp(0.0, 1.0) * 255.0).round() as u8;
    let g = (c.g.clamp(0.0, 1.0) * 255.0).round() as u8;
    let b = (c.b.clamp(0.0, 1.0) * 255.0).round() as u8;
    let a = (c.a * paint_opacity).clamp(0.0, 1.0);
    if a >= 0.999 {
        format!("#{r:02x}{g:02x}{b:02x}")
    } else {
        format!("rgba({r}, {g}, {b}, {})", fmt_num(a))
    }
}

fn fmt_line_height(n: &open_pencil_fig::model::Number, font_size: f64) -> Option<String> {
    match n.units {
        NumberUnits::Pixels if n.value > 0.0 => Some(format!("{}px", fmt_num(n.value))),
        NumberUnits::Percent if n.value > 0.0 => {
            if (n.value - 100.0).abs() < 0.01 && font_size > 0.0 {
                Some("normal".into())
            } else {
                Some(fmt_num(n.value / 100.0))
            }
        }
        _ => None,
    }
}

fn fmt_letter_spacing(n: &open_pencil_fig::model::Number) -> Option<String> {
    if n.value.abs() < 1e-4 {
        return None;
    }
    match n.units {
        NumberUnits::Pixels => Some(format!("{}px", fmt_num(n.value))),
        NumberUnits::Percent => Some(format!("{}em", fmt_num(n.value / 100.0))),
        _ => None,
    }
}

fn style_to_weight(style: &str) -> u16 {
    let s = style.to_ascii_lowercase();
    if s.contains("thin") || s.contains("hairline") {
        100
    } else if s.contains("extralight") || s.contains("extra light") || s.contains("ultralight") {
        200
    } else if s.contains("light") {
        300
    } else if s.contains("medium") {
        500
    } else if s.contains("semibold") || s.contains("semi bold") || s.contains("demibold") {
        600
    } else if s.contains("extrabold") || s.contains("extra bold") || s.contains("ultrabold") {
        800
    } else if s.contains("black") || s.contains("heavy") {
        900
    } else if s.contains("bold") {
        700
    } else {
        400
    }
}

fn map_blend_mode(bm: BlendMode) -> Option<&'static str> {
    Some(match bm {
        BlendMode::Darken => "darken",
        BlendMode::Multiply => "multiply",
        BlendMode::ColorBurn => "color-burn",
        BlendMode::Lighten => "lighten",
        BlendMode::Screen => "screen",
        BlendMode::ColorDodge => "color-dodge",
        BlendMode::Overlay => "overlay",
        BlendMode::SoftLight => "soft-light",
        BlendMode::HardLight => "hard-light",
        BlendMode::Difference => "difference",
        BlendMode::Exclusion => "exclusion",
        BlendMode::Hue => "hue",
        BlendMode::Saturation => "saturation",
        BlendMode::Color => "color",
        BlendMode::Luminosity => "luminosity",
        _ => return None,
    })
}

fn fmt_num(v: f64) -> String {
    if !v.is_finite() {
        return "0".into();
    }
    let r = (v * 100.0).round() / 100.0;
    if (r - r.round()).abs() < 1e-4 {
        format!("{}", r.round() as i64)
    } else {
        let mut s = format!("{r:.2}");
        while s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
        s
    }
}

fn join_styles(styles: &[(String, Option<String>)]) -> String {
    let mut out = String::new();
    for (k, v) in styles {
        if let Some(v) = v {
            if !out.is_empty() {
                out.push_str("; ");
            }
            out.push_str(k);
            out.push_str(": ");
            out.push_str(v);
        }
    }
    out
}

fn esc_attr(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn esc_text(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('\r', "")
        .replace('\n', "<br>")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_clipboard_markers() {
        let meta = base64::engine::general_purpose::STANDARD.encode(r#"{"fileKey":"abc","pasteID":1,"dataType":"scene"}"#);
        let fig = base64::engine::general_purpose::STANDARD.encode(b"fig-kiwi-test");
        let html = format!("<meta charset='utf-8'><span data-metadata='<!--(figmeta){meta}(/figmeta)-->'></span><span data-buffer='<!--(figma){fig}(/figma)-->'></span>");
        let parsed = parse_clipboard_html(&html).unwrap();
        assert_eq!(parsed.file_key, "abc");
        assert_eq!(parsed.data_type, "scene");
        assert_eq!(parsed.bytes, b"fig-kiwi-test");
    }

    /// Layers that ignore Auto Layout are named, and nothing else is (D-252).
    #[test]
    fn layers_that_ignore_auto_layout_are_marked_fixed() {
        let fixed = |case: &str| {
            let tmp = tempfile::tempdir().unwrap();
            let mut p = Project::create(tmp.path(), "t").unwrap();
            let at = std::path::PathBuf::from(p.info().path);
            let page = p.pages()[0].id.clone();
            let bytes = std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../evals/figma/cases").join(case)).unwrap();
            let rep = import_fig_bytes(&mut p, &at, &page, &bytes, case, "fig", "agent:test").unwrap();
            rep.nodes.into_iter().filter(|n| n.fixed).map(|n| n.name).collect::<Vec<_>>()
        };
        let got = fixed("04-gold-preview.fig");
        assert_eq!(got.len(), 6, "{got:?}");
        assert!(got.iter().any(|n| n == "Top Beak"));
        // Auto Layout with nothing held, and plain frames whose layers are all placed freely.
        assert!(fixed("11-auto-layout-align.fig").is_empty());
        assert!(fixed("13-constraints-freeform.fig").is_empty());
    }

    #[test]
    fn decodes_vector_commands_blob() {
        let mut blob = Vec::new();
        blob.push(1); // M 0 0
        blob.extend_from_slice(&0.0f32.to_le_bytes());
        blob.extend_from_slice(&0.0f32.to_le_bytes());
        blob.push(2); // L 10 20.5
        blob.extend_from_slice(&10.0f32.to_le_bytes());
        blob.extend_from_slice(&20.5f32.to_le_bytes());
        blob.push(0); // Z
        assert_eq!(decode_commands_blob(&blob).as_deref(), Some("M0 0 L10 20.5 Z"));
    }

    #[test]
    fn hug_follows_the_frames_own_axes_and_figma_defaults() {
        // As Figma saves them: a vertical card that hugs its height stores no primary sizing.
        let mut card = NodeChange::default();
        card.set_stack_mode(Some(StackMode::Vertical));
        assert_eq!(hugs(&card), (false, true));
        // A horizontal row hugging both axes stores only the counter sizing.
        let mut row = NodeChange::default();
        row.set_stack_mode(Some(StackMode::Horizontal));
        row.set_stack_counter_sizing(Some(StackSize::ResizeToFitWithImplicitSize));
        assert_eq!(hugs(&row), (true, true));
        // A button filling its width is written as fixed on the primary axis.
        let mut button = NodeChange::default();
        button.set_stack_mode(Some(StackMode::Horizontal));
        button.set_stack_primary_sizing(Some(StackSize::Fixed));
        button.set_stack_counter_sizing(Some(StackSize::ResizeToFitWithImplicitSize));
        assert_eq!(hugs(&button), (false, true));
        // A plain frame without auto layout never hugs.
        assert_eq!(hugs(&NodeChange::default()), (false, false));
    }
}
