// SPDX-License-Identifier: AGPL-3.0-only
//! The library's MCP tools (D-200): inspect_source, install_to_library, capture_component,
//! list_library, remove_from_library, update_library_item. Each install asks the user once
//! unless the agent has full access (Settings › Agents, or a Full access dock chat); updates and
//! removal ask the same way (D-232).

use std::collections::HashSet;
use std::sync::{Arc, Mutex, OnceLock};

use serde_json::{Value, json};
use tauri::Emitter;

use super::Mcp;
use super::tools::{Ctx, Out, list, num, opt, req};
use crate::library::install::{self, PatternIn, Req};
use crate::library::source::{self, Source};
use crate::library::{Item, Kind, Library, inspect, registry};

const OFFLINE: &str = "Reading sources needs Online asset search, which is off in Settings. Ask the user to turn it on, or install pasted text (a skill or tokens) with install_to_library({kind, text}).";

fn changed(ctx: &Ctx) {
    let _ = ctx.app.emit("library-changed", ());
}

fn item_json(it: &Item) -> Value {
    json!({"id": it.id, "kind": it.kind, "name": it.name, "summary": it.summary, "source": it.source, "license": it.license, "files": it.files.len(), "triggers": it.triggers, "use": it.usage()})
}

fn fetch_blocking(src: Source) -> Result<Arc<source::Tree>, String> {
    source::fetch(&src)
}

/// Asks before an install, unless the agent has full access.
async fn consent(ctx: &Ctx, mcp: &Arc<Mcp>, title: &str, detail: String) -> Result<(), String> {
    if mcp.ask(&ctx.app, &ctx.client, title.into(), detail).await {
        Ok(())
    } else {
        Err("the user did not allow it".into())
    }
}

/// A source as a person reads it: no scheme, no `/tree/<commit>`.
fn short_source(s: &str) -> String {
    let s = s.trim_start_matches("https://").trim_start_matches("www.");
    match s.split_once("/tree/") {
        Some((repo, rest)) => match rest.split_once('/') {
            Some((_, path)) => format!("{repo}/{path}"),
            None => repo.to_owned(),
        },
        None => s.to_owned(),
    }
}

fn describe(items: &[Item]) -> String {
    items
        .iter()
        .map(|i| {
            let n = i.files.len();
            format!("{} · {} · {} · {n} file{} · {}", i.kind.name(), i.name, if i.license.is_empty() { "licence unknown" } else { &i.license }, if n == 1 { "" } else { "s" }, short_source(&i.source))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Installs into a scratch library first: errors come before the question, and the question
/// names exactly what will be installed.
async fn install_asked(ctx: &Ctx, mcp: &Arc<Mcp>, tree: Option<Arc<source::Tree>>, req: Req, title: &str) -> Result<Vec<Item>, String> {
    let (t2, r2) = (tree.clone(), req.clone());
    let preview = tokio::task::spawn_blocking(move || {
        static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!("beryl-lib-preview-{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
        let out = install::install(&Library::at(dir.join("library")), t2.as_deref(), r2);
        let _ = std::fs::remove_dir_all(&dir);
        out
    })
    .await
    .map_err(|e| e.to_string())??;
    consent(ctx, mcp, title, describe(&preview)).await?;
    let lib = Library::of(&ctx.app);
    let items = tokio::task::spawn_blocking(move || install::install(&lib, tree.as_deref(), req)).await.map_err(|e| e.to_string())??;
    changed(ctx);
    Ok(items)
}

fn kind_of(a: &Value) -> Result<Kind, String> {
    let k = req(a, "kind")?;
    Kind::parse(&k).ok_or_else(|| format!("kind {k}: use skill, font, icons, kit, style or reference"))
}

/// Hosts this thread was allowed to open for captures.
fn allowed_hosts() -> &'static Mutex<HashSet<String>> {
    static H: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    H.get_or_init(Default::default)
}

/// Asks once per site before a page is opened for a capture.
async fn may_open(ctx: &Ctx, mcp: &Arc<Mcp>, url: &str, host: &str) -> Result<(), String> {
    let host = format!("{}|{host}", ctx.client);
    if allowed_hosts().lock().unwrap_or_else(|e| e.into_inner()).contains(&host) {
        return Ok(());
    }
    if !mcp.ask(&ctx.app, &ctx.client, "Open this page to capture a component?".into(), url.to_owned()).await {
        return Err("the user did not allow opening that page".into());
    }
    allowed_hosts().lock().unwrap_or_else(|e| e.into_inner()).insert(host);
    Ok(())
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tokio::task::spawn_blocking(f).await.map_err(|e| e.to_string())?
}

/// A registry item on the canvas (D-282): its live demo, captured as layers. Without one, its code.
async fn add_from_registry(a: &Value, ctx: &Ctx, mcp: &Arc<Mcp>) -> Result<Out, String> {
    let name = req(a, "name")?;
    let want = opt(a, "registry");
    let (reg, item) = blocking(move || {
        let reg = registry::find(want.as_deref())?;
        let item = registry::item(&reg, &name)?;
        Ok((reg, item))
    })
    .await?;
    let id = item["name"].as_str().unwrap_or_default().to_owned();
    let title = item["title"].as_str().filter(|t| !t.is_empty()).unwrap_or(&id).to_owned();
    let mut why = String::from("no live page shows it");
    if !a.get("code").and_then(Value::as_bool).unwrap_or(false) {
        let width = num(a, "width").unwrap_or(1280.0).clamp(320.0, 2560.0) as u32;
        let selector = opt(a, "selector");
        let urls = opt(a, "url").map_or_else(|| registry::demos(&reg, &item), |u| vec![u]);
        for url in urls {
            let Ok(u) = tauri::Url::parse(&url) else { continue };
            if u.scheme() != "https" {
                continue;
            }
            let probe = url.clone();
            if blocking(move || source::download(&probe, source::MAX_FILE)).await.is_err() {
                continue;
            }
            may_open(ctx, mcp, &url, u.host_str().unwrap_or_default()).await?;
            let c = match crate::devserver::capture(&ctx.app, &url, selector.as_deref(), width).await {
                Ok(c) if !c.light.html.trim().is_empty() => c,
                Ok(_) => continue,
                Err(e) => {
                    why = format!("its page could not be copied: {e}");
                    continue;
                }
            };
            let out = match opt(a, "parent") {
                Some(parent) => {
                    let mut args = json!({"ops": [{"op": "insert_html", "parent": parent, "html": c.light.html, "position": "last"}], "look": true});
                    for k in ["project", "page"] {
                        if let Some(v) = a.get(k) {
                            args[k] = v.clone();
                        }
                    }
                    Box::pin(super::tools::dispatch(ctx, "apply_ops", args)).await?
                }
                None => {
                    let mut args = json!({"name": title, "w": f64::from(c.light.width).max(320.0), "h": f64::from(c.light.height).max(200.0), "html": c.light.html});
                    for k in ["project", "page"] {
                        if let Some(v) = a.get(k) {
                            args[k] = v.clone();
                        }
                    }
                    Box::pin(super::tools::dispatch(ctx, "create_frame", args)).await?
                }
            };
            let mut about = json!({"from": format!("{}/{id}", reg.name), "page": url, "likeness": c.similarity, "next": "These are ordinary layers now: change them, or create_component to reuse them. code: true returns its source instead."});
            if c.similarity < 80 {
                about["check"] = json!("It does not match its page closely: compare it with the page and fix what differs.");
            }
            if !c.light.states.is_empty() {
                about["states"] = json!(c.light.states);
            }
            return Ok(match out {
                Out::Image { png, note } => Out::Image { png, note: format!("{about}\n{note}") },
                Out::Json(mut v) => {
                    v["registry"] = about;
                    Out::Json(v)
                }
                other => other,
            });
        }
    }
    let mut v = registry::code(&item);
    v["name"] = json!(id);
    v["registry"] = json!(reg.name);
    v["added"] = json!(false);
    v["next"] = json!(format!("Nothing was added ({why}). Write it with create_frame or write_html: keep its structure and Tailwind classes, and give its colour names values with set_tokens. If you know a page that shows it, pass url (and selector)."));
    Ok(Out::Json(v))
}

pub async fn call(name: &str, a: &Value, ctx: &Ctx, mcp: &Arc<Mcp>) -> Result<Out, String> {
    match name {
        "inspect_source" => {
            if !ctx.online_assets() {
                return Err(OFFLINE.into());
            }
            let (sources, text) = match (opt(a, "url"), opt(a, "text")) {
                (Some(u), _) => (vec![source::parse(&u).ok_or_else(|| format!("{u} is not a link Beryl can read (https, github.com, owner/repo)"))?], None),
                (None, Some(t)) => (source::extract_links(&t), Some(t)),
                _ => return Err("pass url (one link) or text (what the user pasted)".into()),
            };
            let skill_text = text.as_deref().and_then(inspect::frontmatter);
            if sources.is_empty() {
                return match skill_text {
                    Some((n, _)) => Ok(Out::Json(json!({"sources": [], "pastedSkill": n, "next": ["install_to_library({kind: \"skill\", text: <the pasted text>, source: \"pasted\"})"]}))),
                    None => Err("no links in that text. Pasted skill text needs frontmatter (name, description); notes about a tool are a reference: install_to_library({kind: \"reference\", name, text})".into()),
                };
            }
            let total = sources.len();
            let srcs: Vec<Source> = sources.into_iter().take(12).collect();
            let found = tokio::task::spawn_blocking(move || {
                std::thread::scope(|sc| {
                    let hs: Vec<_> = srcs
                        .iter()
                        .map(|s| {
                            sc.spawn(move || match source::fetch(s) {
                                Ok(tree) => serde_json::to_value(inspect::inspect(&tree)).unwrap_or(Value::Null),
                                Err(e) => json!({"source": s.label(), "error": e}),
                            })
                        })
                        .collect();
                    hs.into_iter().map(|h| h.join().unwrap_or_else(|_| json!({"error": "reading this source failed"}))).collect::<Vec<Value>>()
                })
            })
            .await
            .map_err(|e| e.to_string())?;
            let mut out = json!({"sources": found, "note": "Follow each source's `next`; canvas_guide('library') has the procedure. Install only what is worth keeping."});
            if total > 12 {
                out["skipped"] = json!(format!("{} more links were not read: inspect them next", total - 12));
            }
            if let Some((n, _)) = skill_text {
                out["pastedSkill"] = json!(n);
            }
            Ok(Out::Json(out))
        }

        "install_to_library" => {
            let kind = kind_of(a)?;
            let text = opt(a, "text");
            let raw_source = opt(a, "source");
            let parsed = raw_source.as_deref().filter(|s| !matches!(s.to_ascii_lowercase().as_str(), "pasted" | "text")).map(|s| source::parse(s).ok_or_else(|| format!("source {s} is not a link Beryl can read"))).transpose()?;
            let label = parsed.as_ref().map(Source::label).or(raw_source).unwrap_or_else(|| "pasted".into());
            let patterns: Vec<PatternIn> = match a.get("patterns") {
                Some(v) if !v.is_null() => serde_json::from_value(v.clone()).map_err(|e| format!("patterns: {e}"))?,
                _ => vec![],
            };
            // Kits come from captures and text needs no source: fetch only what has to be read.
            let wants_tree = match kind {
                Kind::Kit => false,
                Kind::Skill | Kind::Style => text.is_none(),
                Kind::Reference => text.is_some() && parsed.is_some(),
                Kind::Font | Kind::Icons => true,
            };
            let tree = match (&parsed, wants_tree) {
                (Some(src), true) => {
                    if !ctx.online_assets() {
                        return Err(OFFLINE.into());
                    }
                    let src = src.clone();
                    Some(tokio::task::spawn_blocking(move || fetch_blocking(src)).await.map_err(|e| e.to_string())??)
                }
                (None, true) if text.is_none() => return Err(format!("a {} needs source (a GitHub repo or https link) or text", kind.name())),
                _ => None,
            };
            let r = Req {
                kind,
                name: opt(a, "name"),
                source: label,
                commit: tree.as_ref().and_then(|t| t.commit.clone()),
                paths: list(a, "paths"),
                text,
                triggers: list(a, "triggers"),
                license: opt(a, "license"),
                summary: opt(a, "summary"),
                patterns,
            };
            let items = install_asked(ctx, mcp, tree, r, "Add to your Beryl library?").await?;
            Ok(Out::Json(json!({"installed": items.iter().map(item_json).collect::<Vec<_>>()})))
        }

        "capture_component" => {
            let url = req(a, "url")?;
            let u = tauri::Url::parse(&url).map_err(|e| format!("{url} is not an address: {e}"))?;
            let local = matches!(u.host_str(), Some("localhost" | "127.0.0.1"));
            if !matches!(u.scheme(), "https" | "http") || (u.scheme() == "http" && !local) {
                return Err("capture from https pages (or http://localhost for your own dev server)".into());
            }
            if !local && !ctx.online_assets() {
                return Err(OFFLINE.into());
            }
            may_open(ctx, mcp, &url, u.host_str().unwrap_or_default()).await?;
            let width = num(a, "width").unwrap_or(1280.0).clamp(320.0, 2560.0) as u32;
            let c = crate::devserver::capture(&ctx.app, &url, opt(a, "selector").as_deref(), width).await?;
            let mut notes = c.light.notes.clone();
            if c.similarity < 80 {
                notes.push(format!("Similarity {} is under 80: compare the two pictures and fix the draft before installing it", c.similarity));
            }
            let v = json!({
                "draft": {"html": c.light.html, "darkHtml": c.dark.as_ref().map(|d| d.html.clone()), "width": c.light.width, "height": c.light.height},
                "similarity": c.similarity,
                "darkSimilarity": c.dark_similarity,
                "states": c.light.states,
                "keyframes": c.light.keyframes,
                "pseudoElements": c.light.pseudo,
                "notes": notes,
                "dropped": c.dropped,
                "pictures": "1: the original on the page; 2: the draft as the canvas draws it (light theme)",
                "next": "Good enough: add it to patterns of install_to_library({kind: \"kit\", …}) with this url as its source. Not yet: write the draft on a scratch frame, fix it, compare again.",
            });
            Ok(Out::Images { pngs: vec![c.original_png, c.result_png], note: v.to_string() })
        }

        "search_registry" => {
            if !ctx.online_assets() {
                return Err(OFFLINE.into());
            }
            let (want, query) = (opt(a, "registry"), opt(a, "query").unwrap_or_default());
            let limit = num(a, "limit").unwrap_or(20.0).clamp(1.0, 60.0) as usize;
            let v = blocking(move || {
                let reg = registry::find(want.as_deref())?;
                let items = registry::search(&reg, &query, limit)?;
                let mut v = json!({"registry": reg.name, "items": items});
                // Without a registry named, others that match the words are offered too.
                if want.is_none() && !query.is_empty() {
                    v["registries"] = json!(registry::directory(&query, 8).unwrap_or_default());
                }
                Ok(v)
            })
            .await?;
            Ok(Out::Json(v))
        }

        "add_from_registry" => {
            if !ctx.online_assets() {
                return Err(OFFLINE.into());
            }
            add_from_registry(a, ctx, mcp).await
        }

        "list_library" => {
            let lib = Library::of(&ctx.app);
            let items = match opt(a, "kind") {
                Some(k) => lib.of_kind(Kind::parse(&k).ok_or_else(|| format!("kind {k}: use skill, font, icons, kit, style or reference"))?),
                None => lib.items(),
            };
            let note = if items.is_empty() { "The library is empty. canvas_guide('library') says how to install what the user pastes." } else { "Use each item as its `use` says." };
            Ok(Out::Json(json!({"items": items.iter().map(item_json).collect::<Vec<_>>(), "note": note})))
        }

        "remove_from_library" => {
            let id = req(a, "id")?;
            let lib = Library::of(&ctx.app);
            let item = lib.find(&id).ok_or_else(|| format!("nothing in the library is called {id}; list_library shows what is there"))?;
            if !mcp.ask(&ctx.app, &ctx.client, "Remove from your Beryl library?".into(), describe(std::slice::from_ref(&item))).await {
                return Err("the user did not allow it".into());
            }
            let removed = lib.remove(&item.id)?;
            changed(ctx);
            Ok(Out::Json(json!({"removed": removed.id})))
        }

        "update_library_item" => {
            let id = req(a, "id")?;
            let lib = Library::of(&ctx.app);
            let item = lib.find(&id).ok_or_else(|| format!("nothing in the library is called {id}; list_library shows what is there"))?;
            install::can_reinstall(&item)?;
            if !ctx.online_assets() {
                return Err(OFFLINE.into());
            }
            consent(ctx, mcp, "Update this library item?", describe(std::slice::from_ref(&item))).await?;
            let before = item.commit.clone();
            let items = tokio::task::spawn_blocking(move || install::reinstall(&lib, &item)).await.map_err(|e| e.to_string())??;
            changed(ctx);
            let now = items.first().and_then(|i| i.commit.clone());
            Ok(Out::Json(json!({"updated": items.iter().map(item_json).collect::<Vec<_>>(), "commit": {"before": before, "now": now}})))
        }

        _ => Err(format!("unknown library tool {name}")),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_library_guide_and_instructions_point_at_each_other() {
        assert!(crate::mcp::guide::has_topic("library"));
        let g = crate::mcp::guide::topic(Some("library")).unwrap();
        for tool in ["inspect_source", "install_to_library", "capture_component", "list_library", "remove_from_library", "update_library_item"] {
            assert!(g.contains(tool), "{tool}");
        }
        assert!(crate::mcp::guide::INSTRUCTIONS.contains("canvas_guide(\"library\")"));
    }
}
