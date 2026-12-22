// SPDX-License-Identifier: AGPL-3.0-only
//! The design system as the views see it (BUILD §11 System, step 10; D-156): tokens, screens and
//! themes copied between projects. Every change sends `design-changed`, from the user's commands,
//! from agents' MCP tools and from peers in a room.

use crate::collab::Cm;
use crate::documents::Workspace;
use beryl_core::components::{Component, Library, LibraryUpdate};
use beryl_core::design::{Screen, Theme, Token};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager};

type Ws<'a> = tauri::State<'a, Arc<Workspace>>;

/// The person at this machine.
const USER: &str = "user:local";

/// The project maps the design views follow.
pub const MAPS: &[&str] = &["tokens", "screens", "modes", "drafts", "components", "tastes", "guidelines", "decisions", "brief", "pins", "rules", "libraries"];

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct DesignChanged {
    pub project: String,
    /// Which part changed: a project map name (`tokens`, `components`, `brief`…).
    pub what: String,
}

pub fn changed(app: &AppHandle, project: &str, what: &str) {
    let _ = app.emit("design-changed", DesignChanged { project: project.to_owned(), what: what.to_owned() });
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DesignSystem {
    pub tokens: Vec<Token>,
    pub screens: Vec<Screen>,
    /// The project's own modes beside light and dark (D-246).
    pub modes: Vec<beryl_core::design::Mode>,
    /// The custom properties and component states every frame gets.
    pub css: String,
    pub components: Vec<Component>,
    pub libraries: Vec<Library>,
    /// Taste boards' records (D-159).
    pub tastes: Vec<beryl_core::taste::Taste>,
    /// Built-in and project motions (D-160).
    pub motions: Vec<beryl_core::motion::Motion>,
    /// Dial panels, one per frame (D-163).
    pub dials: Vec<beryl_core::motion::Dials>,
}

#[tauri::command]
#[specta::specta]
pub fn design_system(ws: Ws<'_>, project: String) -> Result<DesignSystem, String> {
    ws.with(&project, |p| {
        Ok(DesignSystem {
            tokens: p.tokens(),
            screens: p.screens(),
            modes: p.modes(),
            css: p.design_css(),
            components: p.components(),
            libraries: p.libraries(),
            tastes: p.tastes(),
            motions: p.all_motions(),
            dials: p.dials(),
        })
    })
}

/// States of a screen (D-163): adds one (a copy of the shown state) and shows it.
#[tauri::command]
#[specta::specta]
pub fn state_add(ws: Ws<'_>, cm: Cm<'_>, project: String, page: String, frame: String, name: String) -> Result<String, String> {
    cm.ensure_can_edit_nodes(&project)?;
    ws.with(&project, |p| p.add_state(&page, &frame, &name, USER))
}

#[tauri::command]
#[specta::specta]
pub fn state_show(ws: Ws<'_>, cm: Cm<'_>, project: String, page: String, frame: String, name: String) -> Result<(), String> {
    cm.ensure_can_edit_nodes(&project)?;
    ws.with(&project, |p| p.show_state(&page, &frame, &name, USER))
}

/// Mermaid to an editable diagram frame (D-164); returns the frame id.
#[tauri::command]
#[specta::specta]
pub fn diagram_create(ws: Ws<'_>, cm: Cm<'_>, project: String, page: String, mermaid: String, name: Option<String>) -> Result<String, String> {
    cm.ensure_can_edit_nodes(&project)?;
    ws.with(&project, |p| p.create_diagram(&page, &mermaid, name.as_deref(), None, USER).map(|(f, _)| f))
}

/// Removes a frame's dial panel (D-163).
#[tauri::command]
#[specta::specta]
pub fn dials_remove(app: AppHandle, ws: Ws<'_>, cm: Cm<'_>, project: String, frame: String) -> Result<(), String> {
    cm.ensure_can_edit_nodes(&project)?;
    ws.with(&project, |p| p.remove_dials(&frame, USER))?;
    changed(&app, &project, "dials");
    Ok(())
}

/// Adds or replaces a project motion: `keyframes` is the body of an `@keyframes` rule.
#[tauri::command]
#[specta::specta]
pub fn motion_put(app: AppHandle, ws: Ws<'_>, cm: Cm<'_>, project: String, name: String, keyframes: String, note: Option<String>) -> Result<beryl_core::motion::Motion, String> {
    cm.ensure_can_edit_nodes(&project)?;
    let m = ws.with(&project, |p| p.put_motion(&name, &keyframes, note.as_deref().unwrap_or(""), USER))?;
    changed(&app, &project, "motions");
    Ok(m)
}

#[tauri::command]
#[specta::specta]
pub fn motion_remove(app: AppHandle, ws: Ws<'_>, cm: Cm<'_>, project: String, name: String) -> Result<(), String> {
    cm.ensure_can_edit_nodes(&project)?;
    ws.with(&project, |p| p.remove_motion(&name, USER))?;
    changed(&app, &project, "motions");
    Ok(())
}

/// Adds or edits a token (`was` names it before a rename).
#[tauri::command]
#[specta::specta]
pub fn token_put(app: AppHandle, ws: Ws<'_>, cm: Cm<'_>, project: String, token: Token, was: Option<String>) -> Result<Token, String> {
    cm.ensure_can_edit_nodes(&project)?;
    let t = ws.with(&project, |p| p.put_token(token, was.as_deref(), USER))?;
    changed(&app, &project, "tokens");
    Ok(t)
}

#[tauri::command]
#[specta::specta]
pub fn token_remove(app: AppHandle, ws: Ws<'_>, cm: Cm<'_>, project: String, name: String) -> Result<(), String> {
    cm.ensure_can_edit_nodes(&project)?;
    ws.with(&project, |p| p.remove_token(&name, USER))?;
    changed(&app, &project, "tokens");
    Ok(())
}

/// Adds a mode (D-246), or renames the one with `id`.
#[tauri::command]
#[specta::specta]
pub fn mode_put(app: AppHandle, ws: Ws<'_>, cm: Cm<'_>, project: String, id: Option<String>, name: String) -> Result<beryl_core::design::Mode, String> {
    cm.ensure_can_edit_nodes(&project)?;
    let m = ws.with(&project, |p| p.put_mode(id.as_deref(), &name, USER))?;
    changed(&app, &project, "tokens");
    Ok(m)
}

/// Removes a mode, its values, and the frames' use of it.
#[tauri::command]
#[specta::specta]
pub fn mode_remove(app: AppHandle, ws: Ws<'_>, cm: Cm<'_>, project: String, id: String) -> Result<(), String> {
    cm.ensure_can_edit_nodes(&project)?;
    ws.with(&project, |p| p.remove_mode(&id, USER))?;
    changed(&app, &project, "tokens");
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn screens_set(app: AppHandle, ws: Ws<'_>, cm: Cm<'_>, project: String, screens: Vec<Screen>) -> Result<Vec<Screen>, String> {
    cm.ensure_can_edit_nodes(&project)?;
    let s = ws.with(&project, |p| p.set_screens(screens, USER))?;
    changed(&app, &project, "screens");
    Ok(s)
}

/// The project's theme as text for the clipboard.
#[tauri::command]
#[specta::specta]
pub fn theme_copy(ws: Ws<'_>, project: String) -> Result<String, String> {
    let t = ws.with(&project, |p| Ok(p.theme()))?;
    serde_json::to_string_pretty(&t).map_err(|e| e.to_string())
}

/// Pastes a copied theme: merge keeps tokens the theme lacks, replace removes them. Returns the
/// names a replace removed.
#[tauri::command]
#[specta::specta]
pub fn theme_paste(app: AppHandle, ws: Ws<'_>, cm: Cm<'_>, project: String, text: String, replace: bool) -> Result<Vec<String>, String> {
    cm.ensure_can_edit_nodes(&project)?;
    let theme = Theme::parse(&text)?;
    let removed = ws.with(&project, |p| p.apply_theme(&theme, replace, USER))?;
    changed(&app, &project, "tokens");
    changed(&app, &project, "screens");
    Ok(removed)
}

// ---------- design memory (D-157) ----------

use beryl_core::memory::{Brief, Decision, Pin, Rule, RuleStatus, StyleGuide};

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DesignMemory {
    pub brief: Brief,
    /// The brief's one line for `<beryl_context>`.
    pub brief_line: Option<String>,
    pub pins: Vec<Pin>,
    pub decisions: Vec<Decision>,
    pub guides: Vec<StyleGuide>,
    pub rules: Vec<Rule>,
}

#[tauri::command]
#[specta::specta]
pub fn design_memory(ws: Ws<'_>, project: String) -> Result<DesignMemory, String> {
    ws.with(&project, |p| {
        let brief = p.brief();
        Ok(DesignMemory {
            brief_line: beryl_core::memory::brief_line(&brief.text),
            brief,
            pins: p.pins(),
            decisions: p.decisions(),
            guides: p.style_guides(),
            rules: p.rules(),
        })
    })
}

/// Writes the brief beside the project as `brief.md`, for tools outside Beryl.
pub fn mirror_brief(ws: &Workspace, project: &str) {
    let _ = ws.with(project, |p| {
        let b = p.brief();
        let path = p.dir.join("brief.md");
        if b.text.trim().is_empty() {
            let _ = std::fs::remove_file(path);
        } else {
            let _ = std::fs::write(path, &b.text);
        }
        Ok(())
    });
}

/// A project opened with no brief but a `brief.md` beside it takes that file in.
pub fn adopt_brief_file(ws: &Workspace, project: &str) {
    let _ = ws.with(project, |p| {
        if p.brief().text.trim().is_empty()
            && let Ok(text) = std::fs::read_to_string(p.dir.join("brief.md"))
            && !text.trim().is_empty()
        {
            p.set_brief(&text, "system:brief-file")?;
        }
        Ok(())
    });
}

#[tauri::command]
#[specta::specta]
pub fn brief_set(app: AppHandle, ws: Ws<'_>, cm: Cm<'_>, project: String, text: String) -> Result<Brief, String> {
    cm.ensure_can_edit_nodes(&project)?;
    let b = ws.with(&project, |p| p.set_brief(&text, USER))?;
    mirror_brief(&ws, &project);
    changed(&app, &project, "brief");
    Ok(b)
}

#[tauri::command]
#[specta::specta]
pub fn pin_put(app: AppHandle, ws: Ws<'_>, cm: Cm<'_>, project: String, pin: Pin) -> Result<Pin, String> {
    cm.ensure_can_edit_nodes(&project)?;
    let p = ws.with(&project, |p| p.put_pin(pin, USER))?;
    changed(&app, &project, "pins");
    Ok(p)
}

/// Removes an entry of one of the memory maps (`pins`, `decisions`, `guidelines`, `rules`).
#[tauri::command]
#[specta::specta]
pub fn memory_remove(app: AppHandle, ws: Ws<'_>, cm: Cm<'_>, project: String, map: String, id: String) -> Result<(), String> {
    if !matches!(map.as_str(), "pins" | "decisions" | "guidelines" | "rules") {
        return Err(format!("{map} is not part of design memory"));
    }
    cm.ensure_can_edit_nodes(&project)?;
    ws.with(&project, |p| p.remove_entry(&map, &id, USER))?;
    changed(&app, &project, &map);
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn decision_save(app: AppHandle, ws: Ws<'_>, cm: Cm<'_>, project: String, what: String, why: Option<String>) -> Result<Decision, String> {
    cm.ensure_can_edit_nodes(&project)?;
    let d = ws.with(&project, |p| p.save_decision(&what, why.as_deref(), USER))?;
    changed(&app, &project, "decisions");
    Ok(d)
}

#[tauri::command]
#[specta::specta]
pub fn guide_put(app: AppHandle, ws: Ws<'_>, cm: Cm<'_>, project: String, guide: StyleGuide) -> Result<StyleGuide, String> {
    cm.ensure_can_edit_nodes(&project)?;
    let g = ws.with(&project, |p| p.put_style_guide(guide, USER))?;
    changed(&app, &project, "guidelines");
    Ok(g)
}

/// The user writes a rule (approved at once).
#[tauri::command]
#[specta::specta]
pub fn rule_add(app: AppHandle, ws: Ws<'_>, cm: Cm<'_>, project: String, text: String) -> Result<Rule, String> {
    cm.ensure_can_edit_nodes(&project)?;
    let r = ws.with(&project, |p| p.propose_rule(&text, None, USER))?;
    changed(&app, &project, "rules");
    Ok(r)
}

/// Approves or dismisses a proposal (optionally rewording it), or edits an approved rule.
#[tauri::command]
#[specta::specta]
pub fn rule_set(
    app: AppHandle,
    ws: Ws<'_>,
    cm: Cm<'_>,
    project: String,
    id: String,
    status: RuleStatus,
    text: Option<String>,
) -> Result<Rule, String> {
    cm.ensure_can_edit_nodes(&project)?;
    let r = ws.with(&project, |p| p.set_rule_status(&id, status, text.as_deref(), USER))?;
    changed(&app, &project, "rules");
    Ok(r)
}

/// Looks through the project's chats and decisions for feedback the user repeated.
#[tauri::command]
#[specta::specta]
pub fn rules_distill(app: AppHandle, ws: Ws<'_>, cm: Cm<'_>, project: String) -> Result<Vec<Rule>, String> {
    cm.ensure_can_edit_nodes(&project)?;
    let found = ws.with(&project, |p| p.distill_rules("system:distiller"))?;
    if !found.is_empty() {
        changed(&app, &project, "rules");
    }
    Ok(found)
}

// ---------- components (D-158) ----------

/// Makes a layer a main component.
#[tauri::command]
#[specta::specta]
pub fn component_create(app: AppHandle, ws: Ws<'_>, cm: Cm<'_>, project: String, page: String, node: String, name: Option<String>) -> Result<Component, String> {
    cm.ensure_can_edit_nodes(&project)?;
    let c = ws.with(&project, |p| p.create_component(&page, &node, name.as_deref(), USER))?;
    changed(&app, &project, "components");
    Ok(c)
}

/// Edits a component's definition; its instances follow.
#[tauri::command]
#[specta::specta]
pub fn component_put(app: AppHandle, ws: Ws<'_>, cm: Cm<'_>, project: String, component: Component) -> Result<Component, String> {
    cm.ensure_can_edit_nodes(&project)?;
    let c = ws.with(&project, |p| p.put_component(component, USER))?;
    changed(&app, &project, "components");
    Ok(c)
}

#[tauri::command]
#[specta::specta]
pub fn component_remove(app: AppHandle, ws: Ws<'_>, cm: Cm<'_>, project: String, id: String) -> Result<(), String> {
    cm.ensure_can_edit_nodes(&project)?;
    ws.with(&project, |p| p.remove_component(&id, USER))?;
    changed(&app, &project, "components");
    Ok(())
}

/// Places an instance in `parent` (at `index`, else last); returns its root's id.
#[tauri::command]
#[specta::specta]
#[allow(clippy::too_many_arguments)] // a Tauri command: arguments are the IPC payload
pub fn instance_create(
    ws: Ws<'_>,
    cm: Cm<'_>,
    project: String,
    page: String,
    parent: String,
    component: String,
    index: Option<u32>,
    values: Vec<(String, String)>,
) -> Result<String, String> {
    cm.ensure_can_edit_nodes(&project)?;
    ws.with(&project, |p| p.create_instance(&page, &parent, &component, index.map(|i| i as usize), &values, USER))
}

/// Sets an instance's property values (`null` restores the default) and its state
/// (`default` clears it).
#[tauri::command]
#[specta::specta]
#[allow(clippy::too_many_arguments)] // a Tauri command: arguments are the IPC payload
pub fn instance_props(
    ws: Ws<'_>,
    cm: Cm<'_>,
    project: String,
    page: String,
    root: String,
    values: Vec<(String, Option<String>)>,
    state: Option<String>,
) -> Result<(), String> {
    cm.ensure_can_edit_nodes(&project)?;
    ws.with(&project, |p| p.set_instance_props(&page, &root, &values, state.as_deref().map(Some), USER))
}

/// Drops an instance's overrides (all, or one layer's).
#[tauri::command]
#[specta::specta]
pub fn instance_reset(ws: Ws<'_>, cm: Cm<'_>, project: String, page: String, root: String, only: Option<String>) -> Result<(), String> {
    cm.ensure_can_edit_nodes(&project)?;
    ws.with(&project, |p| p.reset_instance(&page, &root, only.as_deref(), USER))
}

#[tauri::command]
#[specta::specta]
pub fn instance_detach(ws: Ws<'_>, cm: Cm<'_>, project: String, page: String, root: String) -> Result<(), String> {
    cm.ensure_can_edit_nodes(&project)?;
    ws.with(&project, |p| p.detach_instance(&page, &root, USER))
}

#[tauri::command]
#[specta::specta]
pub fn instance_swap(ws: Ws<'_>, cm: Cm<'_>, project: String, page: String, root: String, component: String) -> Result<(), String> {
    cm.ensure_can_edit_nodes(&project)?;
    ws.with(&project, |p| p.swap_instance(&page, &root, &component, USER))
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Published {
    pub path: String,
    pub version: u32,
    pub components: u32,
}

/// Writes the project's `library.json` for other projects.
#[tauri::command]
#[specta::specta]
pub fn library_publish(ws: Ws<'_>, project: String) -> Result<Published, String> {
    ws.with(&project, |p| {
        let (path, version) = p.publish_library()?;
        let components = p.components().iter().filter(|c| c.library.is_none()).count() as u32;
        Ok(Published { path: path.display().to_string(), version, components })
    })
}

/// Subscribes to another project's library (its folder or its `library.json`).
#[tauri::command]
#[specta::specta]
pub fn library_subscribe(app: AppHandle, ws: Ws<'_>, cm: Cm<'_>, project: String, path: String) -> Result<Library, String> {
    cm.ensure_can_edit_nodes(&project)?;
    let l = ws.with(&project, |p| p.subscribe_library(std::path::Path::new(&path), USER))?;
    changed(&app, &project, "libraries");
    changed(&app, &project, "tokens");
    Ok(l)
}

#[tauri::command]
#[specta::specta]
pub fn library_updates(ws: Ws<'_>, project: String) -> Result<Vec<LibraryUpdate>, String> {
    ws.with(&project, |p| Ok(p.library_updates()))
}

#[tauri::command]
#[specta::specta]
pub fn library_accept(app: AppHandle, ws: Ws<'_>, cm: Cm<'_>, project: String, id: String) -> Result<Library, String> {
    cm.ensure_can_edit_nodes(&project)?;
    let l = ws.with(&project, |p| p.accept_library_update(&id, USER))?;
    changed(&app, &project, "libraries");
    changed(&app, &project, "tokens");
    Ok(l)
}

/// Saves an instance's overrides as its variant (or, with `state`, as that state).
#[tauri::command]
#[specta::specta]
pub fn instance_capture(app: AppHandle, ws: Ws<'_>, cm: Cm<'_>, project: String, page: String, root: String, state: Option<String>) -> Result<Component, String> {
    cm.ensure_can_edit_nodes(&project)?;
    let c = ws.with(&project, |p| p.capture_instance(&page, &root, state.as_deref(), USER))?;
    changed(&app, &project, "components");
    Ok(c)
}

/// Marks or clears a layer inside a main component as a named slot.
#[tauri::command]
#[specta::specta]
pub fn component_set_slot(
    app: AppHandle,
    ws: Ws<'_>,
    cm: Cm<'_>,
    project: String,
    page: String,
    layer: String,
    slot: Option<String>,
) -> Result<Vec<beryl_core::components::SlotInfo>, String> {
    cm.ensure_can_edit_nodes(&project)?;
    let (_, slots) = ws.with(&project, |p| p.set_component_slot(&page, &layer, slot.as_deref(), USER))?;
    changed(&app, &project, "components");
    Ok(slots)
}

/// Pushes an instance's overrides straight to its main component so every instance updates.
#[tauri::command]
#[specta::specta]
pub fn instance_push_overrides(
    app: AppHandle,
    ws: Ws<'_>,
    cm: Cm<'_>,
    project: String,
    page: String,
    root: String,
) -> Result<Vec<String>, String> {
    cm.ensure_can_edit_nodes(&project)?;
    let updated = ws.with(&project, |p| p.push_instance_overrides(&page, &root, USER))?;
    changed(&app, &project, "components");
    Ok(updated)
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct VariantMatrixResult {
    pub frame_id: String,
    pub instance_ids: Vec<String>,
}

/// Generates a labeled Variant Matrix frame showcasing every variant and state of a component.
#[tauri::command]
#[specta::specta]
pub fn component_variant_matrix(
    app: AppHandle,
    ws: Ws<'_>,
    cm: Cm<'_>,
    project: String,
    page: String,
    id: String,
) -> Result<VariantMatrixResult, String> {
    cm.ensure_can_edit_nodes(&project)?;
    let (x, y) = ws.with(&project, |p| {
        let pg = p.page(&page)?;
        let mut max_right = f64::NEG_INFINITY;
        let mut min_top = f64::INFINITY;
        for fid in pg.frames() {
            if let Some(b) = pg.node(&fid).and_then(|n| n.frame) {
                max_right = max_right.max(b.x + b.w);
                min_top = min_top.min(b.y);
            }
        }
        Ok(if max_right.is_finite() { (max_right + 96.0, min_top) } else { (80.0, 80.0) })
    })?;
    let (frame_id, instance_ids) = ws.with(&project, |p| p.create_variant_matrix(&page, &id, x, y, USER))?;
    changed(&app, &project, "components");
    Ok(VariantMatrixResult { frame_id, instance_ids })
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ComponentCodeSync {
    pub code: String,
    pub path: String,
    pub export: String,
    pub diff: String,
    pub exists_in_repo: bool,
    pub written: bool,
    #[specta(type = Option<f64>)]
    pub change_id: Option<i64>,
    pub repo_linked: bool,
    pub allow_write: bool,
    /// The repo's file exists and Beryl did not write it: syncing replaces hand-written code, so
    /// it needs `overwrite` (the inspector asks first).
    pub hand_written: bool,
    /// The repo's file already holds exactly this code.
    pub in_sync: bool,
}

/// The first line of every file Sync to code writes, so a later sync knows the file is Beryl's.
const SYNC_MARK: &str = "// Generated by Beryl";

/// Options for `sync_component_code`.
pub struct SyncCodeReq<'a> {
    pub cid: &'a str,
    pub format_name: &'a str,
    pub path_override: Option<&'a str>,
    pub write: bool,
    /// Replace a file Beryl did not write (hand-written code).
    pub overwrite: bool,
    pub by: &'a str,
}

/// Core helper shared by the inspector's "Sync to code" UI and the `sync_component_to_code` MCP tool.
pub fn sync_component_code(
    app: &AppHandle,
    ws: &Workspace,
    project: &str,
    req: SyncCodeReq<'_>,
) -> Result<ComponentCodeSync, String> {
    let SyncCodeReq { cid, format_name, path_override, write, overwrite, by } = req;
    let format = beryl_core::codegen::Format::parse(format_name).ok_or("format is tailwind, jsx or html")?;
    if write && format == beryl_core::codegen::Format::Html {
        return Err("html is a preview: write the component as tailwind or jsx".into());
    }
    let (mut c, body) = ws.with(project, |p| {
        let c = p
            .components()
            .into_iter()
            .find(|x| x.id == cid || x.name.eq_ignore_ascii_case(cid))
            .ok_or_else(|| beryl_core::project::ProjectError::Invalid(format!("no component {cid}")))?;
        let code = p.code(&c.page, &c.main, format)?;
        Ok((c, code))
    })?;
    let code = if format == beryl_core::codegen::Format::Html {
        body
    } else {
        format!("{SYNC_MARK} from the \"{}\" component. Sync to code rewrites this file.\n{body}", c.name.replace(['\n', '\r'], " "))
    };
    let export = c
        .code
        .as_ref()
        .map(|r| r.export.clone())
        .filter(|e| !e.is_empty() && e != "default")
        .unwrap_or_else(|| beryl_core::codegen::component_ident(&c.name));
    let rel_path = path_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .or_else(|| c.code.as_ref().map(|r| r.path.clone()).filter(|p| !p.is_empty()))
        .unwrap_or_else(|| format!("src/components/{export}.tsx"));

    let link = ws.repo_link(project);
    let repo_linked = link.is_some();
    let allow_write = link.as_ref().is_some_and(|l| l.allow_write);
    let existing = link.as_ref().and_then(|l| {
        let target = beryl_core::repo::writable(std::path::Path::new(&l.path), &rel_path).ok()?;
        std::fs::read_to_string(target).ok()
    });
    let exists_in_repo = existing.is_some();
    let hand_written = existing.as_deref().is_some_and(|t| !t.trim().is_empty() && !t.trim_start().starts_with(SYNC_MARK));
    let in_sync = existing.as_deref() == Some(code.as_str());
    let diff = beryl_core::codegen::unified_diff(existing.as_deref().unwrap_or(""), &code, &rel_path);

    let mut written = false;
    let mut change_id = None;
    if write && hand_written && !overwrite {
        return Err(format!(
            "{rel_path} holds hand-written code that Beryl did not generate; writing would replace it with the component's generated code. Read the diff (write: false), then pass overwrite: true to replace it, or a different path to keep it"
        ));
    }
    if write {
        // Already the same code: nothing to write, but the component still links to the file.
        let shown = if in_sync {
            rel_path.clone()
        } else {
            let full = app.state::<Arc<crate::mcp::Mcp>>().full_access(app, by);
            let ch = crate::repo::write_file(ws, project, by, &rel_path, &code, full)?;
            written = true;
            change_id = Some(ch.id);
            ch.path
        };
        let slots = ws.with(project, |p| p.component_slots(&c.id)).unwrap_or_default();
        let prop_names = beryl_core::codegen::code_prop_names(&c, &slots);
        c.code = Some(beryl_core::components::CodeRef { path: shown, export: export.clone(), props: prop_names });
        ws.with(project, |p| p.put_component(c, by))?;
        changed(app, project, "components");
    }

    Ok(ComponentCodeSync {
        code,
        path: rel_path,
        export,
        diff,
        exists_in_repo,
        written,
        change_id,
        repo_linked,
        allow_write,
        hand_written,
        in_sync,
    })
}

/// Previews or writes a component's real TSX/JSX code back to the linked repo.
#[tauri::command]
#[specta::specta]
#[allow(clippy::too_many_arguments)]
pub fn component_code_sync(
    app: AppHandle,
    ws: Ws<'_>,
    cm: Cm<'_>,
    project: String,
    id: String,
    format: String,
    path: Option<String>,
    write: bool,
    overwrite: bool,
) -> Result<ComponentCodeSync, String> {
    if write {
        cm.ensure_can_edit_nodes(&project)?;
    }
    sync_component_code(
        &app,
        &ws,
        &project,
        SyncCodeReq { cid: &id, format_name: &format, path_override: path.as_deref(), write, overwrite, by: USER },
    )
}

/// Imports a component from the linked code repo onto the canvas as a live Beryl main component
/// with mapped variants, boolean toggles, text props, named slots, and a `CodeRef` link.
pub fn import_repo_component(
    app: &AppHandle,
    ws: &Workspace,
    project: &str,
    page: &str,
    component_name: &str,
    parent_frame: Option<&str>,
    origin: &str,
) -> Result<Component, String> {
    let link = crate::repo::linked(ws, project)?;
    let scan = crate::repo::scan(std::path::Path::new(&link.path), false)?;
    // "Button", "src/ui/Button.tsx", or "src/ui/Button.tsx#Button" when a file exports several
    // components or two files export the same name.
    let want = component_name.trim().replace('\\', "/");
    let (want_path, want_name) = match want.split_once('#') {
        Some((p, n)) => (Some(p.trim().to_owned()), n.trim().to_owned()),
        None => (None, want.clone()),
    };
    let hits: Vec<&beryl_core::repo::RepoComponent> = scan
        .components
        .iter()
        .filter(|c| match &want_path {
            Some(p) => c.path.eq_ignore_ascii_case(p) && (c.name.eq_ignore_ascii_case(&want_name) || c.export.eq_ignore_ascii_case(&want_name)),
            None => c.name.eq_ignore_ascii_case(&want_name) || c.path.eq_ignore_ascii_case(&want_name),
        })
        .collect();
    if hits.len() > 1 {
        let which: Vec<String> = hits.iter().map(|c| format!("{}#{}", c.path, c.name)).collect();
        return Err(format!("{component_name:?} matches {} components; name one as path#Name: {}", hits.len(), which.join(", ")));
    }
    let rc = hits
        .first()
        .copied()
        .ok_or_else(|| {
            let sample: Vec<&str> = scan.components.iter().take(8).map(|c| c.name.as_str()).collect();
            format!(
                "no component {component_name:?} in the linked repo. Found: {}",
                if sample.is_empty() { "(none)".into() } else { sample.join(", ") }
            )
        })?
        .clone();

    // Importing the same code component again finds the one already on the canvas.
    let existing = ws.with(project, |p| {
        Ok(p.components().into_iter().find(|c| c.code.as_ref().is_some_and(|r| r.path.eq_ignore_ascii_case(&rc.path) && r.export == rc.export)))
    })?;
    if let Some(c) = existing {
        return Ok(c);
    }

    let mapped = beryl_core::components::map_repo_props(&rc.props);
    // The scaffold's height: a header row, then a row per text prop, toggle and slot.
    let rows = mapped.texts.len().clamp(1, 6) + mapped.booleans.len().min(4) + mapped.slots.len().min(4) * 2;
    let frame_h = (64.0 + 40.0 + rows as f64 * 34.0).clamp(240.0, 900.0);
    let target_frame = match parent_frame {
        Some(f) => f.to_owned(),
        None => {
            let (x, y) = ws.with(project, |p| {
                let pg = p.page(page)?;
                let mut max_right = f64::NEG_INFINITY;
                let mut min_top = f64::INFINITY;
                for fid in pg.frames() {
                    if let Some(b) = pg.node(&fid).and_then(|n| n.frame) {
                        max_right = max_right.max(b.x + b.w);
                        min_top = min_top.min(b.y);
                    }
                }
                Ok(if max_right.is_finite() { (max_right + 96.0, min_top) } else { (80.0, 80.0) })
            })?;
            let fid = ws.with(project, |p| {
                p.create_frame(
                    page,
                    origin,
                    Some(&format!("{} — Code component", rc.name)),
                    beryl_core::model::FrameBox { x, y, w: 420.0, h: frame_h },
                )
            })?;
            ws.with(project, |p| {
                p.apply_ops(
                    page,
                    &beryl_core::ops::OpsRequest {
                        frame: fid.clone(),
                        rev: None,
                        mutation_id: None,
                        ops: vec![beryl_core::ops::Op::SetStyles {
                            id: fid.clone(),
                            styles: beryl_core::ops::Entries::from([
                                ("background", Some("#f8fafc")),
                                ("padding", Some("32px")),
                                ("display", Some("flex")),
                                ("align-items", Some("center")),
                                ("justify-content", Some("center")),
                            ]),
                        }],
                    },
                    origin,
                )
            })?;
            fid
        }
    };

    // Build an editable main component scaffold with real layers wired to the repo component's
    // text props, boolean toggles, and named slots.
    let mut inner = String::new();
    let esc = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('"', "&quot;");
    if mapped.texts.is_empty() {
        inner.push_str(&format!(
            "<h3 data-b-name=\"Title\" style=\"margin:0;font-size:16px;font-weight:600;color:#0f172a\">{}</h3>",
            esc(&rc.name)
        ));
    } else {
        for (i, (pname, def)) in mapped.texts.iter().take(6).enumerate() {
            let sample = if def.is_empty() { pname.as_str() } else { def.as_str() };
            let tag = if i == 0 { "h3" } else { "p" };
            let style = if i == 0 {
                "margin:0;font-size:16px;font-weight:600;color:#0f172a"
            } else {
                "margin:0;font-size:13px;color:#475569"
            };
            inner.push_str(&format!(
                "<{tag} data-b-name=\"{}\" style=\"{style}\">{}</{tag}>",
                esc(pname),
                esc(sample)
            ));
        }
    }
    for (bname, _) in mapped.booleans.iter().take(4) {
        inner.push_str(&format!(
            "<span data-b-name=\"{}\" style=\"display:inline-flex;align-items:center;padding:2px 8px;border-radius:999px;background:rgba(139,92,246,0.1);color:#6d28d9;font-size:11px;font-weight:500;width:fit-content\">{}</span>",
            esc(bname),
            esc(bname)
        ));
    }
    for sname in mapped.slots.iter().take(4) {
        inner.push_str(&format!(
            "<div data-b-name=\"Slot: {}\" style=\"display:flex;align-items:center;gap:8px;padding:10px 12px;border-radius:8px;border:1px dashed rgba(139,92,246,0.45);background:rgba(139,92,246,0.04);min-height:36px\"><p style=\"font-size:11px;color:#7c3aed\">{} slot</p></div>",
            esc(sname),
            esc(sname)
        ));
    }

    let root_html = format!(
        "<div data-b-name=\"{}\" style=\"display:flex;flex-direction:column;gap:10px;padding:20px;border-radius:14px;background:#ffffff;border:1px solid rgba(15,23,42,0.1);min-width:260px;font-family:Geist,Inter,sans-serif\">{inner}</div>",
        esc(&rc.name)
    );
    let inserted = ws.with(project, |p| {
        p.apply_ops(
            page,
            &beryl_core::ops::OpsRequest {
                frame: target_frame.clone(),
                rev: None,
                mutation_id: None,
                ops: vec![beryl_core::ops::Op::InsertHtml {
                    parent: target_frame.clone(),
                    html: root_html,
                    position: beryl_core::ops::Position::Last,
                }],
            },
            origin,
        )
    })?;
    let main_id = inserted
        .created
        .first()
        .cloned()
        .ok_or("could not insert component scaffold")?;

    let mut comp = ws.with(project, |p| p.create_component(page, &main_id, Some(&rc.name), origin))?;

    // Map created child layers by name so props and slots attach cleanly.
    let kids: Vec<(String, String)> = ws.with(project, |p| {
        let pg = p.page(page)?;
        Ok(pg
            .child_ids(Some(&main_id))
            .into_iter()
            .filter_map(|id| pg.node(&id).and_then(|n| n.name.map(|nm| (id, nm))))
            .collect())
    })?;

    for (vname, opts, def) in mapped.variants {
        comp.props.push(beryl_core::components::PropDef {
            name: vname,
            kind: beryl_core::components::PropKind::Variant,
            default: def,
            options: opts,
            targets: vec![],
        });
    }
    for (tname, def) in mapped.texts.iter().take(6) {
        if let Some((lid, _)) = kids.iter().find(|(_, nm)| nm == tname) {
            comp.props.push(beryl_core::components::PropDef {
                name: tname.clone(),
                kind: beryl_core::components::PropKind::Text,
                default: def.clone(),
                options: vec![],
                targets: vec![lid.clone()],
            });
        }
    }
    for (bname, def) in mapped.booleans.iter().take(4) {
        if let Some((lid, _)) = kids.iter().find(|(_, nm)| nm == bname) {
            comp.props.push(beryl_core::components::PropDef {
                name: bname.clone(),
                kind: beryl_core::components::PropKind::Boolean,
                default: def.clone(),
                options: vec![],
                targets: vec![lid.clone()],
            });
        }
    }
    for sname in mapped.slots.iter().take(4) {
        let expected = format!("Slot: {sname}");
        if let Some((lid, _)) = kids.iter().find(|(_, nm)| nm == &expected) {
            let _ = ws.with(project, |p| p.set_component_slot(page, lid, Some(sname), origin));
        }
    }
    comp.code = Some(beryl_core::components::CodeRef {
        path: rc.path.clone(),
        export: rc.export.clone(),
        props: rc.props.iter().map(|p| p.name.clone()).collect(),
    });
    let comp = ws.with(project, |p| p.put_component(comp, origin))?;
    changed(app, project, "components");
    Ok(comp)
}

#[tauri::command]
#[specta::specta]
pub fn component_import_from_repo(
    app: AppHandle,
    ws: Ws<'_>,
    cm: Cm<'_>,
    project: String,
    page: String,
    name: String,
    frame: Option<String>,
) -> Result<Component, String> {
    cm.ensure_can_edit_nodes(&project)?;
    import_repo_component(&app, &ws, &project, &page, &name, frame.as_deref(), USER)
}
