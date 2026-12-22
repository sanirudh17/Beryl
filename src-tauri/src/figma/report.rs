// SPDX-License-Identifier: AGPL-3.0-only
//! Honest import reports and missing-font swap suggestions (BUILD §11, D-176).
//! Shared by Figma (`.fig` and clipboard), `.pen` and `.sketch` importers, the Import Report UI,
//! and the MCP `get_import_report` tool.

use std::collections::{HashMap, VecDeque};
use std::sync::{LazyLock, Mutex};

use serde::{Deserialize, Serialize};
use specta::Type;

/// Per-node fidelity classification (BUILD §11).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum ImportStatus {
    Exact,
    Approximated,
    Rasterized,
    Failed,
}

/// One node's mapping outcome in an import report.
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ImportNodeReport {
    /// Beryl layer id (`data-b-id`), or empty if the node failed before placement.
    pub node_id: String,
    /// Original source id (e.g. Figma `session:local` GUID, `.pen` id, Sketch `do_objectID`).
    pub source_id: String,
    pub name: String,
    pub kind: String,
    pub status: ImportStatus,
    /// Why it was approximated, rasterized or failed; empty for `exact`.
    pub reason: String,
    /// Inside an Auto Layout frame but placed at a fixed position there, so it does not move with
    /// the layout (Figma's "Ignore auto layout", D-252).
    #[serde(default)]
    pub fixed: bool,
}

/// A font family referenced by imported text that Beryl does not bundle or have uploaded.
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct MissingFont {
    pub family: String,
    /// Closest bundled open-licence font face.
    pub suggested_swap: String,
    /// Beryl node ids using this font (so one-click swap updates them all).
    pub node_ids: Vec<String>,
    pub count: u32,
}

/// One font replacement requested from the missing-font dialog or an agent.
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct FontSwap {
    pub from: String,
    pub to: String,
}

/// Summary + per-node breakdown of a completed design import.
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ImportReport {
    pub id: String,
    pub project: String,
    pub page: String,
    /// Human label: filename (`Hero.fig`) or `"Figma clipboard"`.
    pub source: String,
    /// `"fig" | "figma-clipboard" | "pen" | "sketch"`
    pub format: String,
    /// Detected file/schema version (e.g. `"fig-kiwi v102"`).
    pub schema_version: String,
    pub elapsed_ms: u32,
    pub frame_ids: Vec<String>,
    pub tokens_imported: u32,
    pub components_imported: u32,
    pub exact: u32,
    pub approximated: u32,
    pub rasterized: u32,
    pub failed: u32,
    pub nodes: Vec<ImportNodeReport>,
    pub missing_fonts: Vec<MissingFont>,
    /// Warnings that apply to the file as a whole (e.g. truncated archive, unsupported page).
    pub warnings: Vec<String>,
}

impl ImportReport {
    pub fn total_nodes(&self) -> u32 {
        self.exact + self.approximated + self.rasterized + self.failed
    }

    pub fn exact_ratio(&self) -> f64 {
        let total = self.total_nodes();
        if total == 0 { 1.0 } else { f64::from(self.exact) / f64::from(total) }
    }
}

const MAX_REPORTS: usize = 64;

struct Store {
    order: VecDeque<String>,
    by_id: HashMap<String, ImportReport>,
}

static REPORTS: LazyLock<Mutex<Store>> = LazyLock::new(|| {
    Mutex::new(Store { order: VecDeque::new(), by_id: HashMap::new() })
});

pub fn save_report(report: ImportReport) -> ImportReport {
    let mut s = REPORTS.lock().unwrap_or_else(|e| e.into_inner());
    let id = report.id.clone();
    if !s.by_id.contains_key(&id) {
        s.order.push_back(id.clone());
        while s.order.len() > MAX_REPORTS {
            if let Some(old) = s.order.pop_front() {
                s.by_id.remove(&old);
            }
        }
    }
    s.by_id.insert(id, report.clone());
    report
}

pub fn get_report(id: &str) -> Option<ImportReport> {
    let s = REPORTS.lock().unwrap_or_else(|e| e.into_inner());
    s.by_id.get(id).cloned()
}

pub fn latest_report(project: Option<&str>) -> Option<ImportReport> {
    let s = REPORTS.lock().unwrap_or_else(|e| e.into_inner());
    for id in s.order.iter().rev() {
        if let Some(r) = s.by_id.get(id)
            && project.is_none_or(|p| r.project == p)
        {
            return Some(r.clone());
        }
    }
    None
}

/// Bundled OFL-1.1 faces in `src/canvas/fonts.ts` (case-insensitive match).
const BUNDLED_FONTS: [&str; 18] = [
    "inter",
    "geist",
    "geist mono",
    "manrope",
    "dm sans",
    "plus jakarta sans",
    "instrument sans",
    "instrument serif",
    "onest",
    "hedvig letters sans",
    "hedvig letters serif",
    "halant",
    "cal sans",
    "space grotesk",
    "bricolage grotesque",
    "fraunces",
    "newsreader",
    "jetbrains mono",
];

const GENERIC_FONTS: [&str; 9] = [
    "sans-serif",
    "serif",
    "monospace",
    "system-ui",
    "ui-sans-serif",
    "ui-serif",
    "ui-monospace",
    "cursive",
    "fantasy",
];

/// True if Beryl can render `family` natively (bundled OFL face, uploaded project font, or generic).
pub fn is_available_font(family: &str, project_fonts: &[String]) -> bool {
    let lower = family.trim().trim_matches(['"', '\'']).to_ascii_lowercase();
    if lower.is_empty() {
        return true;
    }
    if BUNDLED_FONTS.contains(&lower.as_str()) || GENERIC_FONTS.contains(&lower.as_str()) {
        return true;
    }
    if lower == "halant" || lower == "schibsted grotesk" {
        return true;
    }
    project_fonts.iter().any(|f| f.trim().eq_ignore_ascii_case(&lower))
}

/// Suggests the closest bundled OFL-1.1 replacement for a missing font family.
pub fn suggest_font_swap(family: &str) -> &'static str {
    let lower = family.trim().to_ascii_lowercase();
    if lower.contains("mono")
        || lower.contains("code")
        || lower.contains("consolas")
        || lower.contains("menlo")
        || lower.contains("courier")
        || lower.contains("sf mono")
        || lower.contains("fira")
    {
        return "JetBrains Mono";
    }
    if lower.contains("serif")
        || lower.contains("georgia")
        || lower.contains("garamond")
        || lower.contains("times")
        || lower.contains("playfair")
        || lower.contains("merriweather")
        || lower.contains("lora")
        || lower.contains("caslon")
        || lower.contains("new york")
    {
        return if lower.contains("display") || lower.contains("playfair") {
            "Instrument Serif"
        } else {
            "Newsreader"
        };
    }
    if lower.contains("grotesk") || lower.contains("grotesque") || lower.contains("neue haas") {
        return "Space Grotesk";
    }
    if lower.contains("avenir")
        || lower.contains("proxima")
        || lower.contains("montserrat")
        || lower.contains("poppins")
        || lower.contains("circular")
        || lower.contains("gilroy")
        || lower.contains("plus jakarta")
    {
        return "Plus Jakarta Sans";
    }
    if lower.contains("sf pro")
        || lower.contains("san francisco")
        || lower.contains("helvetica")
        || lower.contains("arial")
        || lower.contains("segoe")
        || lower.contains("roboto")
        || lower.contains("system")
    {
        return "Inter";
    }
    if lower.contains("display") || lower.contains("cal ") || lower.contains("cabinet") {
        return "Bricolage Grotesque";
    }
    "Geist"
}

/// CSS font-family stack for a bundled Beryl face.
pub fn font_stack(family: &str) -> String {
    let clean = family.trim().trim_matches(['"', '\'']);
    let lower = clean.to_ascii_lowercase();
    let fallback = if lower.contains("mono") {
        "monospace"
    } else if lower.contains("serif") || lower == "newsreader" || lower == "fraunces" || lower == "halant" {
        "serif"
    } else {
        "sans-serif"
    };
    if clean.contains(' ') {
        format!("\"{clean}\", {fallback}")
    } else {
        format!("{clean}, {fallback}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn font_swap_picks_sensible_open_faces() {
        assert_eq!(suggest_font_swap("SF Pro Text"), "Inter");
        assert_eq!(suggest_font_swap("SF Mono"), "JetBrains Mono");
        assert_eq!(suggest_font_swap("Georgia"), "Newsreader");
        assert_eq!(suggest_font_swap("Avenir Next"), "Plus Jakarta Sans");
        assert!(is_available_font("Inter", &[]));
        assert!(is_available_font("Geist", &[]));
        assert!(!is_available_font("SF Pro Display", &[]));
        assert!(is_available_font("BrandCustom", &["BrandCustom".into()]));
    }
}
