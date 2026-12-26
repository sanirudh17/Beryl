// SPDX-License-Identifier: AGPL-3.0-only
//! Component registries in shadcn's format (D-282): shadcn/ui and the compatible ones in its public
//! directory. A registry is JSON at fixed addresses; nothing it holds is ever run here. A live demo
//! page, where there is one, is captured by the caller.

use serde_json::{Value, json};

use super::source::{self, Source};

const SHADCN: &str = "https://ui.shadcn.com/r/styles/new-york-v4/{name}.json";
const DIRECTORY: &str = "https://ui.shadcn.com/r/registries.json";
/// The most source text returned for one item.
const MAX_CODE: usize = 24_000;

#[derive(Debug, Clone, PartialEq)]
pub struct Registry {
    pub name: String,
    pub homepage: String,
    /// The address of an item, with `{name}` in it.
    pub template: String,
}

fn shadcn() -> Registry {
    Registry { name: "@shadcn".into(), homepage: "https://ui.shadcn.com".into(), template: SHADCN.into() }
}

fn read(url: &str) -> Result<Value, String> {
    let tree = source::fetch(&Source::Url(url.to_owned())).map_err(|e| {
        if e.contains("401") || e.contains("403") { format!("{url} needs an account (a paid registry): {e}") } else { e }
    })?;
    let bytes = tree.files.values().next().ok_or("the address is empty")?;
    serde_json::from_slice(bytes).map_err(|_| format!("{url} is not a registry file (JSON)"))
}

fn text<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or_default()
}

fn origin(url: &str) -> String {
    url.split('/').take(3).collect::<Vec<_>>().join("/")
}

/// Item names go into an address: no paths, no queries.
fn safe_name(n: &str) -> bool {
    !n.is_empty() && n.len() <= 80 && !n.starts_with('.') && n.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

fn listed(directory: &Value) -> Vec<Registry> {
    directory
        .as_array()
        .into_iter()
        .flatten()
        .filter(|r| r["health"]["hidden"].as_bool() != Some(true))
        .filter_map(|r| {
            let template = text(r, "url").replace("{style}", "new-york-v4");
            (template.starts_with("https://") && template.contains("{name}")).then(|| Registry { name: text(r, "name").into(), homepage: text(r, "homepage").trim_end_matches('/').into(), template })
        })
        .collect()
}

/// A registry by its name (`@magicui`), a site, or the address of its JSON.
pub fn find(want: Option<&str>) -> Result<Registry, String> {
    let w = want.unwrap_or_default().trim().trim_end_matches('/');
    let key = w.trim_start_matches('@').to_ascii_lowercase();
    if matches!(key.as_str(), "" | "shadcn" | "shadcn/ui" | "shadcn-ui" | "https://ui.shadcn.com" | "ui.shadcn.com") {
        return Ok(shadcn());
    }
    if w.starts_with("https://") {
        if w.contains("{name}") {
            return Ok(Registry { name: w.into(), homepage: origin(w), template: w.into() });
        }
        if w.ends_with(".json") {
            let base = w.rsplit_once('/').map_or(w, |(b, _)| b);
            return Ok(Registry { name: origin(w), homepage: origin(w), template: format!("{base}/{{name}}.json") });
        }
    } else if w.contains("://") {
        return Err("a registry address starts with https://".into());
    }
    let all = listed(&read(DIRECTORY)?);
    let site = origin(w);
    if let Some(r) = all.iter().find(|r| r.name.trim_start_matches('@').eq_ignore_ascii_case(&key) || (w.starts_with("https://") && origin(&r.homepage) == site)) {
        return Ok(r.clone());
    }
    if w.starts_with("https://") {
        return Ok(Registry { name: site.clone(), homepage: site.clone(), template: format!("{site}/r/{{name}}.json") });
    }
    let near: Vec<&str> = all.iter().filter(|r| r.name.to_ascii_lowercase().contains(&key)).take(6).map(|r| r.name.as_str()).collect();
    Err(format!("no registry is called {w}.{}", if near.is_empty() { " Pass its https address, or search_registry with a query lists some.".into() } else { format!(" Close: {}", near.join(", ")) }))
}

/// Registries in the public directory that match a search, best ranked first.
pub fn directory(query: &str, limit: usize) -> Result<Vec<Value>, String> {
    let v = read(DIRECTORY)?;
    let words: Vec<String> = query.to_ascii_lowercase().split_whitespace().map(str::to_owned).collect();
    let mut hits: Vec<&Value> = v
        .as_array()
        .into_iter()
        .flatten()
        .filter(|r| r["health"]["hidden"].as_bool() != Some(true))
        .filter(|r| {
            let t = format!("{} {}", text(r, "name"), text(r, "description")).to_ascii_lowercase();
            words.iter().all(|w| t.contains(w.as_str()))
        })
        .collect();
    let score = |r: &Value| r["ranking"]["score"].as_f64().unwrap_or(0.0);
    hits.sort_by(|a, b| score(b).total_cmp(&score(a)));
    Ok(hits.into_iter().take(limit).map(|r| json!({"registry": r["name"], "about": text(r, "description").chars().take(140).collect::<String>()})).collect())
}

/// What an item is, for the kinds that can be placed; None for hooks, fonts, themes and the like.
fn kind(i: &Value) -> Option<&'static str> {
    match text(i, "type") {
        "registry:ui" => Some("component"),
        "registry:block" | "registry:page" => Some("block"),
        "registry:component" => Some("component"),
        "registry:example" => Some("example"),
        _ => None,
    }
}

fn matches(items: &[Value], query: &str, limit: usize) -> Vec<Value> {
    let q = query.trim().to_ascii_lowercase();
    let words: Vec<&str> = q.split_whitespace().collect();
    let mut hits: Vec<(u32, &Value, &str)> = items
        .iter()
        .filter_map(|i| {
            let k = kind(i)?;
            let name = text(i, "name").to_ascii_lowercase();
            let all = format!("{name} {} {} {}", text(i, "title"), text(i, "description"), i["categories"]).to_ascii_lowercase();
            if !words.iter().all(|w| all.contains(w)) {
                return None;
            }
            let exact = u32::from(name != q.replace(' ', "-")) * 4;
            let in_name = u32::from(!words.iter().all(|w| name.contains(w))) * 2;
            Some((exact + in_name + u32::from(k == "example"), i, k))
        })
        .collect();
    hits.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| text(a.1, "name").cmp(text(b.1, "name"))));
    hits.into_iter()
        .take(limit)
        .map(|(_, i, k)| {
            let mut v = json!({"name": i["name"], "kind": k});
            let about = [text(i, "description"), text(i, "title")].into_iter().find(|s| !s.is_empty()).unwrap_or_default();
            if !about.is_empty() {
                v["about"] = json!(about.chars().take(140).collect::<String>());
            }
            v
        })
        .collect()
}

pub fn search(reg: &Registry, query: &str, limit: usize) -> Result<Vec<Value>, String> {
    let list = read(&reg.template.replace("{name}", "registry")).or_else(|_| read(&reg.template.replace("{name}", "index")))?;
    let items = list["items"].as_array().or_else(|| list.as_array()).ok_or("that registry has no list of its items: add_from_registry with the item's name still works")?;
    Ok(matches(items, query, limit))
}

pub fn item(reg: &Registry, name: &str) -> Result<Value, String> {
    if !safe_name(name) {
        return Err(format!("{name} is not an item name"));
    }
    let v = read(&reg.template.replace("{name}", name)).map_err(|e| if e.contains("404") { format!("{} has no item called {name}: search_registry lists them", reg.name) } else { e })?;
    if v["name"].is_string() { Ok(v) } else { Err(format!("{name} is not a registry item")) }
}

/// Pages that may show the item live, most likely first.
pub fn demos(reg: &Registry, item: &Value) -> Vec<String> {
    let name = text(item, "name");
    if reg.name == "@shadcn" {
        let view = |n: &str| format!("https://ui.shadcn.com/view/new-york-v4/{n}");
        return if text(item, "type") == "registry:ui" { vec![view(&format!("{name}-demo")), view(name)] } else { vec![view(name)] };
    }
    if !reg.homepage.starts_with("https://") {
        return vec![];
    }
    let home = origin(&reg.homepage);
    vec![format!("{home}/docs/components/{name}"), format!("{home}/docs/{name}"), format!("{home}/components/{name}")]
}

/// The item's own code and theme values, for writing it as HTML by hand.
pub fn code(item: &Value) -> Value {
    let mut left = MAX_CODE;
    let mut cut = false;
    let files: Vec<Value> = item["files"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|f| {
            let body = f["content"].as_str()?;
            let part: String = body.chars().take(left).collect();
            left -= part.chars().count();
            cut |= part.len() < body.len();
            (!part.is_empty()).then(|| json!({"path": f["path"], "code": part}))
        })
        .collect();
    let mut v = json!({"files": files, "uses": item["registryDependencies"], "cssVars": item["cssVars"]});
    if cut {
        v["cut"] = json!("the code is longer than what is shown");
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn items_are_found_by_name_first_and_only_what_can_be_placed() {
        let items = vec![
            json!({"name": "button-group", "type": "registry:ui"}),
            json!({"name": "button", "type": "registry:ui", "description": "A button"}),
            json!({"name": "button-demo", "type": "registry:example"}),
            json!({"name": "login-01", "type": "registry:block", "description": "A form with a button"}),
            json!({"name": "use-button", "type": "registry:hook"}),
        ];
        let names: Vec<String> = matches(&items, "button", 10).iter().map(|v| v["name"].as_str().unwrap().to_owned()).collect();
        assert_eq!(names, ["button", "button-group", "button-demo", "login-01"]);
        assert_eq!(matches(&items, "", 2).len(), 2);
    }

    #[test]
    fn registries_resolve_without_the_directory_when_they_can() {
        assert_eq!(find(None).unwrap(), shadcn());
        assert_eq!(find(Some("@shadcn")).unwrap(), shadcn());
        assert_eq!(find(Some("https://a.dev/r/card.json")).unwrap().template, "https://a.dev/r/{name}.json");
        assert_eq!(find(Some("https://a.dev/x/{name}")).unwrap().template, "https://a.dev/x/{name}");
        assert!(find(Some("http://a.dev/r/x.json")).is_err());
        for bad in ["../x", "a/b", "a?b", "", ".."] {
            assert!(item(&shadcn(), bad).is_err(), "{bad}");
        }
        let dir = json!([{"name": "@a", "homepage": "https://a.dev/", "url": "https://a.dev/{style}/{name}.json"}, {"name": "@b", "url": "http://b.dev/{name}"}, {"name": "@c", "url": "https://c.dev/{name}", "health": {"hidden": true}}]);
        assert_eq!(listed(&dir), vec![Registry { name: "@a".into(), homepage: "https://a.dev".into(), template: "https://a.dev/new-york-v4/{name}.json".into() }]);
    }

    #[test]
    fn long_code_is_cut_and_says_so() {
        let v = code(&json!({"files": [{"path": "a", "content": "x".repeat(MAX_CODE + 5)}, {"path": "b", "content": "y"}]}));
        assert_eq!(v["files"].as_array().unwrap().len(), 1);
        assert!(v["cut"].is_string());
    }
}
