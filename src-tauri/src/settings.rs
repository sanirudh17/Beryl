// SPDX-License-Identifier: AGPL-3.0-only
//! Persisted app settings: appearance, accent, tone and panel layout.
//!
//! Settings are machine-local (never synced) and live in `app.db` in the app
//! data directory, as one JSON document. Every field has a default so an older
//! file always loads; first launch is Solid and follows the system theme.

use std::path::Path;
use std::sync::Mutex;

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use specta::Type;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type, Default)]
#[serde(rename_all = "camelCase")]
pub enum ThemePref {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type, Default)]
#[serde(rename_all = "camelCase")]
pub enum Material {
    #[default]
    Solid,
    Glass,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type, Default)]
#[serde(rename_all = "camelCase")]
pub enum AccentPreset {
    #[default]
    Cobalt,
    Beryl,
    Iris,
    Jade,
    Graphite,
    Custom,
}

/// How often a project is backed up on its own when it is opened (D-204). Never by default:
/// backups are made when asked for (Back up now, and before Delete project).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type, Default)]
#[serde(rename_all = "camelCase")]
pub enum AutoBackup {
    #[default]
    Never,
    Daily,
    Weekly,
}

impl AutoBackup {
    /// Days between automatic backups; 0 for never.
    pub fn days(self) -> u8 {
        match self {
            AutoBackup::Never => 0,
            AutoBackup::Daily => 1,
            AutoBackup::Weekly => 7,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type, Default)]
#[serde(rename_all = "camelCase")]
pub enum Tone {
    #[default]
    Neutral,
    Cool,
    Warm,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type, Default)]
#[serde(rename_all = "camelCase")]
pub enum CanvasBgPreset {
    #[default]
    Default,
    LightGrey,
    White,
    Dark,
    Black,
    Custom,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", default)]
pub struct Accent {
    pub preset: AccentPreset,
    /// OKLCH hue in whole degrees (0–359), used when `preset` is `Custom`.
    pub custom_hue: u16,
}

impl Default for Accent {
    fn default() -> Self {
        Self { preset: AccentPreset::Cobalt, custom_hue: 255 }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", default)]
pub struct CanvasBg {
    pub preset: CanvasBgPreset,
    /// `#rrggbb`, used when `preset` is `Custom`.
    pub custom: String,
}

impl Default for CanvasBg {
    fn default() -> Self {
        Self { preset: CanvasBgPreset::Default, custom: "#F0F1F3".into() }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type, Default)]
#[serde(rename_all = "camelCase")]
pub enum DockMode {
    #[default]
    Docked,
    Floating,
    Bubble,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type, Default)]
#[serde(rename_all = "camelCase")]
pub enum DockSide {
    #[default]
    Right,
    Bottom,
}

/// Where the drawing tools sit (D-194): a pill at the bottom of the canvas, or the rail on the left.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type, Default)]
#[serde(rename_all = "camelCase")]
pub enum ToolsPosition {
    #[default]
    Bottom,
    Left,
}

/// Framed: the canvas sits between the side panels. Full: it fills the window and the panels
/// float over it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type, Default)]
#[serde(rename_all = "camelCase")]
pub enum CanvasMode {
    #[default]
    Framed,
    Full,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", default)]
pub struct DockLayout {
    pub mode: DockMode,
    pub side: DockSide,
    pub open: bool,
    pub width: u32,
    pub height: u32,
    /// Floating window or bubble position, in CSS px from the canvas area's top-left.
    pub x: i32,
    pub y: i32,
    /// The floating dock is shrunk to a small pill where its header was (D-194).
    pub minimized: bool,
    /// The floating dock was opened from the bubble: minimizing it goes back to the bubble, not to
    /// the floating pill; closing it closes it (D-203).
    pub from_bubble: bool,
}

impl Default for DockLayout {
    fn default() -> Self {
        Self {
            mode: DockMode::Docked,
            side: DockSide::Right,
            open: false,
            width: 360,
            height: 300,
            x: 120,
            y: 120,
            minimized: false,
            from_bubble: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", default)]
pub struct PanelLayout {
    pub left_width: u32,
    pub right_width: u32,
    pub left_open: bool,
    pub right_open: bool,
    pub minimap: bool,
    pub dock: DockLayout,
    pub tools: ToolsPosition,
    pub canvas: CanvasMode,
}

impl Default for PanelLayout {
    fn default() -> Self {
        Self {
            left_width: 248,
            right_width: 264,
            left_open: true,
            right_open: true,
            minimap: true,
            dock: DockLayout::default(),
            tools: ToolsPosition::default(),
            canvas: CanvasMode::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub theme: ThemePref,
    pub material: Material,
    pub accent: Accent,
    pub tone: Tone,
    pub canvas_bg: CanvasBg,
    pub panels: PanelLayout,
    /// How see-through Glass is, 0 (frosted, nearly solid) to 100 (clearest). Default 50.
    pub glass_transparency: u8,
    /// Where new projects are saved; none for the default folder in Documents.
    pub project_dir: Option<String>,
    /// Keyless online asset search (Iconify, svgl, Openverse, Wikimedia). Bundled sets work offline.
    pub online_assets: bool,
    /// How many agent turns run at once (BUILD §9 process manager); 1–8, default 4. More wait their turn.
    pub agent_limit: u8,
    /// Taste boards may open a website in a hidden window to measure it (D-159). Off until the
    /// user allows it; agents can measure sites only when it is on.
    pub measure_sites: bool,
    /// The first-run welcome (detect agents, connect apps, choose appearance) was finished or
    /// skipped.
    pub onboarded: bool,
    /// A two-finger swipe up or down (or a mouse wheel) zooms at the pointer; off, it pans as in
    /// a browser. Default on.
    pub scroll_zooms: bool,
    /// Full access for every agent (Settings › Agents › Permissions, D-232): nothing is asked,
    /// destructive steps included, and the Code tab's consents count as given. Off by default:
    /// each step outside the canvas asks first. (The name dates from D-200's library installs.)
    pub library_without_asking: bool,
    /// Agents change pages only through drafts the user applies (D-247). Off by default.
    pub agent_drafts: bool,
    /// Automatic backups when a project opens; never unless chosen (D-204).
    pub auto_backup: AutoBackup,
    /// The skills every agent reads before its first design write (D-214): bundled topics or
    /// library ones (`lib/<name>`). The user's to change as better skills come along.
    pub core_skills: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: ThemePref::default(),
            material: Material::default(),
            accent: Accent::default(),
            tone: Tone::default(),
            canvas_bg: CanvasBg::default(),
            panels: PanelLayout::default(),
            glass_transparency: 50,
            project_dir: None,
            online_assets: true,
            agent_limit: 4,
            measure_sites: false,
            onboarded: false,
            scroll_zooms: true,
            library_without_asking: false,
            agent_drafts: false,
            auto_backup: AutoBackup::Never,
            core_skills: crate::mcp::skills::DEFAULT_CORE.iter().map(|s| (*s).to_owned()).collect(),
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("settings database: {0}")]
    Db(#[from] rusqlite::Error),
    #[error("settings json: {0}")]
    Json(#[from] serde_json::Error),
}

/// The settings document in `app.db`.
pub struct SettingsStore {
    conn: Mutex<Connection>,
}

const KEY: &str = "settings";

impl SettingsStore {
    pub fn open(path: &Path) -> Result<Self, StoreError> {
        let conn = Connection::open(path)?;
        Self::init(conn)
    }

    pub fn in_memory() -> Result<Self, StoreError> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Self, StoreError> {
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.execute_batch("CREATE TABLE IF NOT EXISTS kv (key TEXT PRIMARY KEY, value TEXT NOT NULL)")?;
        Ok(Self { conn: Mutex::new(conn) })
    }

    pub fn load(&self) -> Result<Settings, StoreError> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let raw: Option<String> =
            conn.query_row("SELECT value FROM kv WHERE key = ?1", params![KEY], |r| r.get(0)).optional()?;
        Ok(match raw {
            // A document that no longer parses falls back to defaults rather than blocking launch.
            Some(json) => serde_json::from_str(&json).unwrap_or_default(),
            None => Settings::default(),
        })
    }

    pub fn save(&self, settings: &Settings) -> Result<(), StoreError> {
        let json = serde_json::to_string(settings)?;
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "INSERT INTO kv (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![KEY, json],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_launch_is_solid_and_follows_the_system() {
        let s = SettingsStore::in_memory().unwrap().load().unwrap();
        assert_eq!(s.material, Material::Solid);
        assert_eq!(s.theme, ThemePref::System);
        assert_eq!(s.accent.preset, AccentPreset::Cobalt);
        assert_eq!(s.tone, Tone::Neutral);
    }

    #[test]
    fn settings_round_trip_through_the_store() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("app.db");
        let mut s = Settings {
            material: Material::Glass,
            theme: ThemePref::Dark,
            accent: Accent { preset: AccentPreset::Custom, custom_hue: 140 },
            ..Default::default()
        };
        s.panels.left_width = 300;
        SettingsStore::open(&path).unwrap().save(&s).unwrap();
        assert_eq!(SettingsStore::open(&path).unwrap().load().unwrap(), s);
    }

    #[test]
    fn older_or_partial_documents_fill_in_defaults() {
        let s: Settings = serde_json::from_str(r#"{"material":"glass"}"#).unwrap();
        assert_eq!(s.material, Material::Glass);
        assert_eq!(s.panels, PanelLayout::default());
    }

    #[test]
    fn tools_start_at_the_bottom_on_a_framed_canvas_and_the_dock_is_not_minimized() {
        // Documents written before these settings existed (D-194).
        let s: Settings = serde_json::from_str(r#"{"panels":{"dock":{"mode":"floating"}}}"#).unwrap();
        assert_eq!(s.panels.tools, ToolsPosition::Bottom);
        assert_eq!(s.panels.canvas, CanvasMode::Framed);
        assert!(!s.panels.dock.minimized);
        let left: Settings =
            serde_json::from_str(r#"{"panels":{"tools":"left","canvas":"full","dock":{"minimized":true}}}"#).unwrap();
        assert_eq!(left.panels.tools, ToolsPosition::Left);
        assert_eq!(left.panels.canvas, CanvasMode::Full);
        assert!(left.panels.dock.minimized);
    }

    #[test]
    fn a_corrupt_document_loads_defaults() {
        let store = SettingsStore::in_memory().unwrap();
        store
            .conn
            .lock()
            .unwrap()
            .execute("INSERT INTO kv (key, value) VALUES ('settings', '{not json')", [])
            .unwrap();
        assert_eq!(store.load().unwrap(), Settings::default());
    }
}
