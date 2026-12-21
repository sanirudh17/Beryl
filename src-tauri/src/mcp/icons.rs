// SPDX-License-Identifier: AGPL-3.0-only
//! Bundled icon and logo sets for agents (`search_icons`, `search_logos`): no network, no keys.
//!
//! Built by `scripts/build-icons.mjs` from Lucide (ISC), Tabler Icons (MIT), Phosphor (MIT) and
//! Simple Icons (CC0; the logos are their owners' trademarks). See NOTICE.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

use serde::Deserialize;
use serde_json::{Map, Value, json};

#[derive(Deserialize)]
struct Set {
    id: String,
    name: String,
    license: String,
    url: String,
    #[serde(rename = "viewBox")]
    view_box: String,
    attrs: Map<String, Value>,
    /// `[name, tags, body]`, or `[slug, title | aliases, path, hex]` for logos.
    icons: Vec<Vec<String>>,
}

const ICON_SETS: &[(&str, &[u8])] = &[
    ("lucide", include_bytes!("../../assets/icons/lucide.json.z")),
    ("tabler", include_bytes!("../../assets/icons/tabler.json.z")),
    ("phosphor", include_bytes!("../../assets/icons/phosphor.json.z")),
];
const LOGOS: &[u8] = include_bytes!("../../assets/icons/simple-icons.json.z");

fn load(bytes: &[u8]) -> Set {
    let raw = miniz_oxide::inflate::decompress_to_vec_zlib(bytes).expect("bundled icon set is valid zlib");
    serde_json::from_slice(&raw).expect("bundled icon set is valid JSON")
}

fn icon_sets() -> &'static [Set] {
    static SETS: OnceLock<Vec<Set>> = OnceLock::new();
    SETS.get_or_init(|| ICON_SETS.iter().map(|(_, b)| load(b)).collect())
}

fn logos() -> &'static Set {
    static SET: OnceLock<Set> = OnceLock::new();
    SET.get_or_init(|| load(LOGOS))
}

/// Decompresses the sets ahead of the first search, off the request path.
/// Icon sets installed in the library (D-200), read once per file version.
fn library_sets() -> Vec<Arc<Set>> {
    use crate::library::Kind;
    type Cache = Mutex<HashMap<PathBuf, (u64, Arc<Set>)>>;
    static CACHE: OnceLock<Cache> = OnceLock::new();
    let Some(lib) = crate::library::global() else { return Vec::new() };
    let cache = CACHE.get_or_init(Default::default);
    let mut out = Vec::new();
    for it in lib.of_kind(Kind::Icons) {
        let Some(path) = it.files.first().and_then(|f| lib.file(Kind::Icons, f)) else { continue };
        let Ok(len) = std::fs::metadata(&path).map(|m| m.len()) else { continue };
        let mut c = cache.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((l, set)) = c.get(&path).filter(|(l, _)| *l == len) {
            let _ = l;
            out.push(set.clone());
            continue;
        }
        let Ok(bytes) = std::fs::read(&path) else { continue };
        let Some(set) = miniz_oxide::inflate::decompress_to_vec_zlib(&bytes).ok().and_then(|raw| serde_json::from_slice::<Set>(&raw).ok()) else { continue };
        let set = Arc::new(set);
        c.insert(path, (len, set.clone()));
        out.push(set);
    }
    out
}

/// Whether `id` is a set searched on this machine: bundled or installed in the library.
pub fn is_local_set(id: &str) -> bool {
    let id = id.trim().to_ascii_lowercase();
    icon_sets().iter().any(|s| s.id == id) || library_sets().iter().any(|s| s.id == id)
}

pub fn warm() {
    std::thread::spawn(|| {
        icon_sets();
        logos();
    });
}

/// How well `name` and `tags` match the query words: whole-name matches first, then name
/// prefixes and parts, then tags. 0 means no match.
fn score(words: &[String], name: &str, tags: &str) -> u32 {
    let name = name.to_ascii_lowercase();
    let tags = tags.to_ascii_lowercase();
    let joined = words.join("-");
    let mut s = if name == joined { 1000 } else { 0 };
    for w in words {
        let part = name.split(['-', '_', ' ']).any(|p| p == w);
        let hit = if part {
            60
        } else if name.starts_with(w.as_str()) {
            40
        } else if name.contains(w.as_str()) {
            25
        } else if tags.split([' ', '|']).any(|t| t == w) {
            15
        } else if tags.contains(w.as_str()) {
            5
        } else {
            return 0;
        };
        s += hit;
    }
    // Shorter names are the plainer icon ("home" before "home-heart-filled-off").
    s * 10 + 9u32.saturating_sub(name.len() as u32 / 4)
}

fn words(q: &str) -> Vec<String> {
    q.to_ascii_lowercase().split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_owned).collect()
}

fn svg(set: &Set, body: &str, size: u32, attrs: &Map<String, Value>) -> String {
    let mut a = format!(r#"xmlns="http://www.w3.org/2000/svg" viewBox="{}" width="{size}" height="{size}""#, set.view_box);
    for (k, v) in attrs {
        // The root's namespace is written once above; a set installed by an older build may
        // still carry a stray `:xmlns` or `xmlns:*` from its source files.
        if k.contains("xmlns") || k.starts_with(':') {
            continue;
        }
        if let Some(v) = v.as_str() {
            a.push_str(&format!(r#" {k}="{v}""#));
        }
    }
    format!("<svg {a}>{body}</svg>")
}

/// `search_icons`: the best matches across the bundled sets (or one set), as ready-to-insert SVG.
pub fn search_icons(query: &str, set: Option<&str>, limit: usize, size: u32, stroke: Option<f64>) -> Value {
    let ws = words(query);
    let lib = library_sets();
    let sets: Vec<&Set> = icon_sets().iter().chain(lib.iter().map(|s| s.as_ref())).collect();
    if let Some(w) = set.filter(|w| !sets.iter().any(|s| s.id == *w)) {
        let ids: Vec<&str> = sets.iter().map(|s| s.id.as_str()).collect();
        return json!({ "count": 0, "results": [], "note": format!("no icon set {w}; sets: {}", ids.join(", ")) });
    }
    if ws.is_empty() {
        return json!({ "sets": sets.iter().map(|s| json!({"id": s.id, "name": s.name, "icons": s.icons.len(), "license": s.license, "url": s.url})).collect::<Vec<_>>() });
    }
    let mut hits: Vec<(u32, &Set, &Vec<String>)> = Vec::new();
    for s in sets.iter().copied().filter(|s| set.is_none_or(|w| w == s.id)) {
        for i in &s.icons {
            let sc = score(&ws, &i[0], i.get(1).map_or("", String::as_str));
            if sc > 0 {
                hits.push((sc, s, i));
            }
        }
    }
    hits.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.2[0].cmp(&b.2[0])));
    let results: Vec<Value> = hits
        .iter()
        .take(limit)
        .map(|(_, s, i)| {
            let mut attrs = s.attrs.clone();
            if let (Some(w), true) = (stroke, attrs.contains_key("stroke-width")) {
                attrs.insert("stroke-width".into(), json!(w.to_string()));
            }
            json!({ "id": format!("{}:{}", s.id, i[0]), "svg": svg(s, &i[2], size, &attrs) })
        })
        .collect();
    json!({ "count": hits.len(), "results": results, "note": "Insert the svg with write_html. Keep one set per design; color follows currentColor." })
}

/// Icons by exact name from one bundled or library set: one call for a whole design's icons.
/// `None` when the set is not local (look it up online).
pub fn icons_by_name(set: &str, names: &[String], size: u32, stroke: Option<f64>) -> Option<Value> {
    let lib = library_sets();
    let s = icon_sets().iter().chain(lib.iter().map(|s| s.as_ref())).find(|s| s.id == set)?;
    let mut attrs = s.attrs.clone();
    if let (Some(w), true) = (stroke, attrs.contains_key("stroke-width")) {
        attrs.insert("stroke-width".into(), json!(w.to_string()));
    }
    let mut results = Vec::new();
    let mut missing = Vec::new();
    for n in names {
        match s.icons.iter().find(|i| i[0] == *n) {
            Some(i) => results.push(json!({ "id": format!("{}:{}", s.id, i[0]), "svg": svg(s, &i[2], size, &attrs) })),
            None => missing.push(n.clone()),
        }
    }
    Some(json!({ "count": results.len(), "results": results, "missing": missing }))
}

/// `search_logos`: brand marks by name, in the brand colour or in currentColor.
pub fn search_logos(query: &str, limit: usize, size: u32, mono: bool) -> Value {
    let ws = words(query);
    let set = logos();
    let mut hits: Vec<(u32, &Vec<String>)> =
        set.icons.iter().filter_map(|i| Some((score(&ws, &i[0], i.get(1)?), i)).filter(|(s, _)| *s > 0)).collect();
    hits.sort_by_key(|h| std::cmp::Reverse(h.0));
    let results: Vec<Value> = hits
        .iter()
        .take(limit)
        .map(|(_, i)| {
            let hex = i.get(3).map_or("000000", String::as_str);
            let fill = if mono { "currentColor".to_owned() } else { format!("#{hex}") };
            let title = i[1].split(" | ").next().unwrap_or(&i[0]);
            let body = format!(r#"<path d="{}"/>"#, i[2]);
            let attrs = Map::from_iter([("fill".to_owned(), json!(fill)), ("role".to_owned(), json!("img")), ("aria-label".to_owned(), json!(title))]);
            json!({ "id": format!("simple-icons:{}", i[0]), "brand": title, "hex": format!("#{hex}"), "svg": svg(set, &body, size, &attrs) })
        })
        .collect();
    json!({ "count": hits.len(), "results": results, "note": "Logos are their owners' trademarks: use them to refer to the brand (integrations, sign-in buttons), never as this product's own mark." })
}

#[cfg(test)]
mod tests {
    #[test]
    fn finds_icons_by_name_and_tag() {
        let r = super::search_icons("home", None, 5, 24, None);
        let first = r["results"][0]["id"].as_str().unwrap();
        assert!(first.ends_with(":home") || first.ends_with(":house"), "{first}");
        assert!(r["results"][0]["svg"].as_str().unwrap().starts_with("<svg xmlns"));
        let tag = super::search_icons("anchor", Some("lucide"), 3, 20, Some(1.5));
        assert!(tag["results"][0]["svg"].as_str().unwrap().contains(r#"stroke-width="1.5""#));
        // Three bundled sets, all listed; sets the user installed in the Library come after them,
        // so the count depends on the machine (D-238).
        assert_eq!(super::icon_sets().len(), 3);
        let listed = super::search_icons("", None, 5, 24, None)["sets"].as_array().unwrap().clone();
        for s in super::icon_sets() {
            assert!(listed.iter().any(|x| x["id"] == s.id.as_str()), "{} not listed", s.id);
        }
    }

    #[test]
    fn stray_namespace_attributes_are_dropped() {
        let set: super::Set = serde_json::from_value(serde_json::json!({
            "id": "old", "name": "Old", "license": "MIT", "url": "", "viewBox": "0 0 24 24",
            "attrs": {":xmlns": "http://www.w3.org/2000/svg", "xmlns:xlink": "x", "fill": "none"}, "icons": []
        }))
        .unwrap();
        let svg = super::svg(&set, "<path d=\"M0 0\"/>", 24, &set.attrs);
        assert_eq!(svg.matches("xmlns").count(), 1, "{svg}");
        assert!(svg.contains(r#"fill="none""#) && !svg.contains(":xmlns"));
    }

    #[test]
    fn finds_logos_in_brand_colour() {
        let r = super::search_logos("github", 3, 24, false);
        assert_eq!(r["results"][0]["id"], "simple-icons:github");
        assert!(r["results"][0]["svg"].as_str().unwrap().contains("fill=\"#181717\""));
    }
}
