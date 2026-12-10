// SPDX-License-Identifier: AGPL-3.0-only
//! `search_assets`: one search over everything the Assets panel offers (design-kit patterns,
//! icons, brand logos, backgrounds, materials, the project's components), so an agent finds
//! anything the user could insert and places it with `insert_asset`.

use serde_json::{Value, json};

use super::{assets, icons, kits};

/// The asset kinds, in the order results are listed.
pub const KINDS: [&str; 6] = ["pattern", "component", "icon", "logo", "background", "material"];

const MATERIALS: [(&str, &str); 5] = [
    ("clear", "Clear glass: barely tinted, sharp backdrop"),
    ("regular", "Regular frosted material, the default for bars and panels"),
    ("frosted", "Heavy frost: soft blur for sheets and popovers"),
    ("tinted", "Tinted glass in the accent colour"),
    ("dark", "Dark smoked glass for overlays on bright content"),
];

fn words(q: &str) -> Vec<String> {
    q.to_ascii_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
        .collect()
}

/// How many query words the text contains (0 with no query: everything matches equally).
fn score(ws: &[String], hay: &str) -> usize {
    let hay = hay.to_ascii_lowercase();
    ws.iter().filter(|w| hay.contains(w.as_str())).count()
}

/// Search every asset kind. `components` is the project's component list (from list_components).
pub fn search(query: &str, kinds: &[String], limit: usize, components: &[Value]) -> Value {
    let ws = words(query);
    let want = |k: &str| kinds.is_empty() || kinds.iter().any(|x| x == k);
    let keep = |s: usize| ws.is_empty() || s > 0;
    let mut out: Vec<(usize, Value)> = Vec::new();

    if want("pattern") {
        let kit_names: Vec<(String, String)> = kits::all_kits().into_iter().map(|k| (k.id, k.name)).collect();
        for p in kits::all_pattern_metas() {
            let kit = kit_names.iter().find(|(id, _)| *id == p.kit_id).map(|(_, n)| n.as_str()).unwrap_or("");
            let s = score(&ws, &format!("{} {} {} {} {} {} pattern kit", p.id, p.name, p.summary, p.category, kit, p.tags.join(" ")));
            if keep(s) {
                out.push((s, json!({"kind": "pattern", "id": format!("pattern:{}", p.id), "name": p.name, "kit": kit, "summary": p.summary, "size": [p.default_width, p.default_height]})));
            }
        }
    }
    if want("component") {
        for c in components {
            let name = c.get("name").and_then(Value::as_str).unwrap_or("");
            let desc = c.get("description").and_then(Value::as_str).unwrap_or("");
            let s = score(&ws, &format!("{name} {desc} component"));
            if keep(s) && let Some(id) = c.get("id").and_then(Value::as_str) {
                out.push((s + 1, json!({"kind": "component", "id": format!("component:{id}"), "name": name, "summary": desc})));
            }
        }
    }
    if want("icon") && !ws.is_empty() {
        let hits = icons::search_icons(query, None, 8, 24, None);
        for r in hits["results"].as_array().into_iter().flatten() {
            if let Some(id) = r.get("id").and_then(Value::as_str) {
                out.push((ws.len().max(1), json!({"kind": "icon", "id": format!("icon:{id}"), "name": id})));
            }
        }
    }
    if want("logo") && !ws.is_empty() {
        let hits = icons::search_logos(query, 4, 24, false);
        for r in hits["results"].as_array().into_iter().flatten() {
            if let Some(id) = r.get("id").and_then(Value::as_str) {
                let brand = r.get("brand").and_then(Value::as_str).unwrap_or(id);
                out.push((ws.len().max(1), json!({"kind": "logo", "id": format!("logo:{id}"), "name": brand, "summary": "A brand's own mark: only to refer to that brand"})));
            }
        }
    }
    if want("background") {
        for b in assets::all_backgrounds(None) {
            let s = score(&ws, &format!("{} {} {} {} background ground", b.id, b.name, b.mood, b.theme));
            if keep(s) {
                out.push((s, json!({"kind": "background", "id": format!("background:{}", b.id), "name": b.name, "summary": format!("{} {} ground, text {}", b.theme, b.mood, b.text_color)})));
            }
        }
    }
    if want("material") {
        for (id, summary) in MATERIALS {
            let s = score(&ws, &format!("{id} {summary} material glass blur"));
            if keep(s) {
                out.push((s, json!({"kind": "material", "id": format!("material:{id}"), "name": id, "summary": summary})));
            }
        }
    }

    // Best matches first, kinds in panel order among equals.
    let rank = |v: &Value| KINDS.iter().position(|k| Some(*k) == v["kind"].as_str()).unwrap_or(9);
    out.sort_by(|a, b| b.0.cmp(&a.0).then(rank(&a.1).cmp(&rank(&b.1))));
    let total = out.len();
    let results: Vec<Value> = out.into_iter().take(limit).map(|(_, v)| v).collect();
    json!({
        "count": total,
        "results": results,
        "note": "Place one with insert_asset(id, frame or parent). Photos: search_images (online), then insert_asset with the image URL."
    })
}

/// The bundled icon or brand logo with this id (`lucide:house`, `simple-icons:github`), as SVG.
pub fn svg_for(id: &str, size: u32, logo: bool) -> Option<String> {
    let (set, name) = id.split_once(':')?;
    let hits = if logo {
        icons::search_logos(name, 30, size, false)
    } else {
        icons::search_icons(&name.replace('-', " "), Some(set), 60, size, None)
    };
    hits["results"]
        .as_array()?
        .iter()
        .find(|r| r["id"].as_str() == Some(id))
        .and_then(|r| r["svg"].as_str())
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    #[test]
    fn finds_the_frost_navbar_and_lists_every_kind() {
        let v = super::search("frost navbar", &[], 10, &[]);
        assert_eq!(v["results"][0]["id"], "pattern:frost-glass-nav");
        let all = super::search("", &[], 500, &[]);
        let kinds: std::collections::HashSet<&str> =
            all["results"].as_array().unwrap().iter().filter_map(|r| r["kind"].as_str()).collect();
        for k in ["pattern", "background", "material"] {
            assert!(kinds.contains(k), "{k}");
        }
    }

    #[test]
    fn icon_ids_round_trip_to_svg() {
        let v = super::search("house", &["icon".into()], 3, &[]);
        let id = v["results"][0]["id"].as_str().unwrap().trim_start_matches("icon:").to_owned();
        assert!(super::svg_for(&id, 24, false).unwrap().starts_with("<svg"));
    }
}
