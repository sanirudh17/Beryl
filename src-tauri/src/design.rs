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
use tauri::{AppHandle, Emitter};

type Ws<'a> = tauri::State<'a, Arc<Workspace>>;

/// The person at this machine.
const USER: &str = "user:local";

/// The project maps the design views follow.
pub const MAPS: &[&str] = &["tokens", "screens", "components", "tastes", "guidelines", "decisions", "brief", "pins", "rules", "libraries"];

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
