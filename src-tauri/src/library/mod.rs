// SPDX-License-Identifier: AGPL-3.0-only
//! The design library (D-200): one app-wide store of what agents install from what the user
//! pastes — skills, fonts, icon sets, kits of patterns, styles and references — so every project
//! and every agent can use them from then on.
//!
//! Layout under the app's config folder: `library/library.json` (the manifest) and one folder per
//! kind (`skills/`, `fonts/`, `icons/`, `kits/`, `styles/`, `references/`). The manifest is the
//! only index; files a manifest entry does not list are not served.

pub mod fontname;
pub mod fonts;
pub mod inspect;
pub mod install;
pub mod registry;
pub mod source;

use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use specta::Type;
use tauri::{AppHandle, Manager};

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Type)]
#[serde(rename_all = "lowercase")]
#[serde(rename = "LibraryKind")]
pub enum Kind {
    Skill,
    Font,
    Icons,
    Kit,
    Style,
    Reference,
}

impl Kind {
    pub const ALL: [Kind; 6] = [Kind::Skill, Kind::Font, Kind::Icons, Kind::Kit, Kind::Style, Kind::Reference];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Skill => "skill",
            Kind::Font => "font",
            Kind::Icons => "icons",
            Kind::Kit => "kit",
            Kind::Style => "style",
            Kind::Reference => "reference",
        }
    }

    /// The folder this kind's files live in.
    pub fn folder(self) -> &'static str {
        match self {
            Kind::Skill => "skills",
            Kind::Font => "fonts",
            Kind::Icons => "icons",
            Kind::Kit => "kits",
            Kind::Style => "styles",
            Kind::Reference => "references",
        }
    }

    pub fn parse(s: &str) -> Option<Kind> {
        let s = s.trim().to_ascii_lowercase();
        let s = s.trim_end_matches('s');
        Kind::ALL.into_iter().find(|k| k.name().trim_end_matches('s') == s || (s == "icon" && *k == Kind::Icons))
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Type)]
#[serde(rename_all = "camelCase")]
#[serde(rename = "LibraryItem")]
pub struct Item {
    /// `<kind>:<slug>`.
    pub id: String,
    pub kind: Kind,
    pub slug: String,
    pub name: String,
    /// One line: what it is and when to use it.
    pub summary: String,
    /// The URL it came from, or "pasted".
    pub source: String,
    pub commit: Option<String>,
    pub license: String,
    /// Paths relative to the kind's folder.
    pub files: Vec<String>,
    /// Phrases that, in an agent's task, mean this item applies (skills and references).
    pub triggers: Vec<String>,
    /// Milliseconds since the epoch.
    pub installed: f64,
    pub updated: f64,
    /// Per kind: font families and faces, icon count, pattern ids, …
    #[specta(skip)]
    pub detail: Value,
}

impl Item {
    pub fn new(kind: Kind, slug: &str, name: &str) -> Item {
        let now = now_ms();
        Item {
            id: format!("{}:{slug}", kind.name()),
            kind,
            slug: slug.to_owned(),
            name: name.to_owned(),
            summary: String::new(),
            source: "pasted".into(),
            commit: None,
            license: "unknown".into(),
            files: Vec::new(),
            triggers: Vec::new(),
            installed: now,
            updated: now,
            detail: Value::Null,
        }
    }

    /// How an agent reaches this item once it is installed.
    pub fn usage(&self) -> String {
        match self.kind {
            Kind::Skill | Kind::Reference => format!("canvas_guide(\"lib/{}\"); pick_skills now finds it", self.slug),
            Kind::Font => format!("font-family: '{}' in any frame (copied into the project on first use); the font picker lists it under Library", self.name),
            Kind::Icons => format!("search_icons(query, set: \"{}\")", self.slug),
            Kind::Kit => format!("list_design_kits(\"library\"), then get_design_pattern(\"{}/<pattern>\")", self.slug),
            Kind::Style => format!("apply_taste(id: \"{}\", scope: \"project\")", self.id),
        }
    }
}

#[derive(Serialize, Deserialize, Default)]
struct Manifest {
    version: u32,
    items: Vec<Item>,
}

pub struct Library {
    pub root: PathBuf,
    lock: Mutex<()>,
}

static GLOBAL: std::sync::OnceLock<Arc<Library>> = std::sync::OnceLock::new();

/// Makes the app's library the one every reader sees (set once, in setup).
pub fn set_global(lib: Arc<Library>) {
    let _ = GLOBAL.set(lib);
}

/// The app's library, for code without an `AppHandle` (kits, icons, the skill index).
pub fn global() -> Option<Arc<Library>> {
    GLOBAL.get().cloned()
}

pub fn now_ms() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as f64).unwrap_or(0.0)
}

/// Lowercase letters, digits and single dashes, at most 48 characters; never empty.
pub fn slug(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
        if out.len() >= 48 {
            break;
        }
    }
    let out = out.trim_matches('-').to_owned();
    if out.is_empty() { "item".into() } else { out }
}

/// A relative path that stays inside its folder: no root, no drive, no `..`.
pub fn safe_rel(p: &str) -> Option<PathBuf> {
    let path = Path::new(p);
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::Normal(x) => out.push(x),
            Component::CurDir => {}
            _ => return None,
        }
    }
    (!out.as_os_str().is_empty()).then_some(out)
}

impl Library {
    pub fn at(root: PathBuf) -> Self {
        Library { root, lock: Mutex::new(()) }
    }

    /// The app's library (managed state, made in setup).
    pub fn of(app: &AppHandle) -> Arc<Library> {
        app.state::<Arc<Library>>().inner().clone()
    }

    fn manifest_path(&self) -> PathBuf {
        self.root.join("library.json")
    }

    fn load(&self) -> Manifest {
        std::fs::read(self.manifest_path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    fn save(&self, m: &Manifest) -> Result<(), String> {
        std::fs::create_dir_all(&self.root).map_err(|e| format!("library folder: {e}"))?;
        let tmp = self.root.join("library.json.tmp");
        let json = serde_json::to_vec_pretty(&Manifest { version: 1, items: m.items.clone() }).map_err(|e| e.to_string())?;
        std::fs::write(&tmp, json).map_err(|e| format!("library manifest: {e}"))?;
        std::fs::rename(&tmp, self.manifest_path()).map_err(|e| format!("library manifest: {e}"))
    }

    pub fn items(&self) -> Vec<Item> {
        self.load().items
    }

    pub fn of_kind(&self, kind: Kind) -> Vec<Item> {
        self.items().into_iter().filter(|i| i.kind == kind).collect()
    }

    /// By id (`skill:x`), by slug, or by name (case-insensitive).
    pub fn find(&self, key: &str) -> Option<Item> {
        let k = key.trim().to_lowercase();
        let items = self.items();
        items.iter().find(|i| i.id == k).or_else(|| items.iter().find(|i| i.slug == k)).or_else(|| items.iter().find(|i| i.name.to_lowercase() == k)).cloned()
    }

    pub fn dir(&self, kind: Kind) -> PathBuf {
        self.root.join(kind.folder())
    }

    /// A file of an item, if the path is safe.
    pub fn file(&self, kind: Kind, rel: &str) -> Option<PathBuf> {
        safe_rel(rel).map(|r| self.dir(kind).join(r))
    }

    /// Adds the item, or replaces the one with its id (keeping the first install date).
    pub fn upsert(&self, mut item: Item) -> Result<Item, String> {
        let _g = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut m = self.load();
        if let Some(old) = m.items.iter_mut().find(|i| i.id == item.id) {
            item.installed = old.installed;
            item.updated = now_ms();
            *old = item.clone();
        } else {
            m.items.push(item.clone());
        }
        self.save(&m)?;
        Ok(item)
    }

    /// Removes the item and its files (and folders they leave empty).
    pub fn remove(&self, key: &str) -> Result<Item, String> {
        let _g = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut m = self.load();
        let k = key.trim().to_lowercase();
        let i = m
            .items
            .iter()
            .position(|i| i.id == k || i.slug == k)
            .ok_or_else(|| format!("nothing in the library is called {key}; list_library shows what is there"))?;
        let item = m.items.remove(i);
        let base = self.dir(item.kind);
        for f in &item.files {
            if let Some(rel) = safe_rel(f) {
                let path = base.join(&rel);
                let _ = std::fs::remove_file(&path);
                let mut dir = path.parent().map(Path::to_path_buf);
                while let Some(d) = dir {
                    if d == base || !d.starts_with(&base) || std::fs::remove_dir(&d).is_err() {
                        break;
                    }
                    dir = d.parent().map(Path::to_path_buf);
                }
            }
        }
        self.save(&m)?;
        Ok(item)
    }
}

#[tauri::command]
#[specta::specta]
pub fn library_list(app: AppHandle) -> Vec<Item> {
    Library::of(&app).items()
}

#[tauri::command]
#[specta::specta]
pub fn library_remove(app: AppHandle, id: String) -> Result<Item, String> {
    let item = Library::of(&app).remove(&id)?;
    use tauri::Emitter;
    let _ = app.emit("library-changed", ());
    Ok(item)
}

/// Fetches an item's source again and reinstalls it (Settings → Library's Update).
#[tauri::command]
#[specta::specta]
pub async fn library_update(app: AppHandle, id: String) -> Result<Vec<Item>, String> {
    if !app.state::<Arc<crate::AppState>>().online_assets() {
        return Err("Updating fetches the source again: turn on Online asset search in Settings → Agents".into());
    }
    let lib = Library::of(&app);
    let item = lib.find(&id).ok_or_else(|| format!("nothing in the library is called {id}"))?;
    let items = tokio::task::spawn_blocking(move || install::reinstall(&lib, &item)).await.map_err(|e| e.to_string())??;
    use tauri::Emitter;
    let _ = app.emit("library-changed", ());
    Ok(items)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lib() -> (tempfile::TempDir, Library) {
        let d = tempfile::tempdir().unwrap();
        let l = Library::at(d.path().join("library"));
        (d, l)
    }

    #[test]
    fn upsert_then_items_round_trips() {
        let (d, l) = lib();
        l.upsert(Item::new(Kind::Skill, "a", "A")).unwrap();
        l.upsert(Item::new(Kind::Font, "inter", "Inter")).unwrap();
        let again = Library::at(d.path().join("library"));
        let ids: Vec<String> = again.items().into_iter().map(|i| i.id).collect();
        assert_eq!(ids, ["skill:a", "font:inter"]);
    }

    #[test]
    fn upsert_replaces_by_id() {
        let (_d, l) = lib();
        let first = l.upsert(Item::new(Kind::Skill, "a", "A")).unwrap();
        let mut b = Item::new(Kind::Skill, "a", "A two");
        b.installed = first.installed + 1000.0;
        l.upsert(b).unwrap();
        let items = l.items();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].name, "A two");
        assert_eq!(items[0].installed, first.installed, "the first install date is kept");
    }

    #[test]
    fn remove_deletes_files() {
        let (_d, l) = lib();
        let dir = l.dir(Kind::Skill).join("x");
        std::fs::create_dir_all(dir.join("references")).unwrap();
        std::fs::write(dir.join("SKILL.md"), "# x").unwrap();
        std::fs::write(dir.join("references/a.md"), "# a").unwrap();
        let mut it = Item::new(Kind::Skill, "x", "X");
        it.files = vec!["x/SKILL.md".into(), "x/references/a.md".into()];
        l.upsert(it).unwrap();
        l.remove("skill:x").unwrap();
        assert!(!dir.exists(), "the skill's folder is gone");
        assert!(l.dir(Kind::Skill).exists(), "the kind's folder stays");
        assert!(l.items().is_empty());
    }

    #[test]
    fn remove_unknown_names_the_choices() {
        let (_d, l) = lib();
        assert!(l.remove("nope").unwrap_err().contains("list_library"));
    }

    #[test]
    fn find_by_id_slug_or_name() {
        let (_d, l) = lib();
        l.upsert(Item::new(Kind::Font, "plus-jakarta-sans", "Plus Jakarta Sans")).unwrap();
        assert!(l.find("font:plus-jakarta-sans").is_some());
        assert!(l.find("plus-jakarta-sans").is_some());
        assert!(l.find("plus jakarta sans").is_some());
        assert!(l.find("inter").is_none());
    }

    #[test]
    fn slug_and_paths_are_safe() {
        assert_eq!(slug("Bklit UI / Charts!"), "bklit-ui-charts");
        assert_eq!(slug("../etc"), "etc");
        assert_eq!(slug("!!!"), "item");
        assert!(safe_rel("../x").is_none());
        assert!(safe_rel("/abs").is_none());
        assert!(safe_rel("C:/x").is_none() || cfg!(not(windows)));
        assert_eq!(safe_rel("a/./b.md"), Some(PathBuf::from("a").join("b.md")));
    }

    #[test]
    fn kinds_parse_loosely() {
        assert_eq!(Kind::parse("Skills"), Some(Kind::Skill));
        assert_eq!(Kind::parse("icon"), Some(Kind::Icons));
        assert_eq!(Kind::parse("icons"), Some(Kind::Icons));
        assert_eq!(Kind::parse("references"), Some(Kind::Reference));
        assert_eq!(Kind::parse("widget"), None);
    }
}
