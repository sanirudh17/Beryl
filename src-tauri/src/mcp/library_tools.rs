// SPDX-License-Identifier: AGPL-3.0-only
//! The library's MCP tools (D-200): inspect_source, install_to_library, capture_component,
//! list_library, remove_from_library, update_library_item. Each install asks the user once
//! (unless Settings → Library allows installs without asking); removal and updates always ask.

use std::collections::HashSet;
use std::sync::{Arc, Mutex, OnceLock};

use serde_json::{Value, json};
use tauri::{Emitter, Manager};

use super::Mcp;
use super::tools::{Ctx, Out, list, num, opt, req};
use crate::AppState;
use crate::library::install::{self, PatternIn, Req};
use crate::library::source::{self, Source};
use crate::library::{Item, Kind, Library, inspect};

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

/// Asks before an install, unless the user lets agents install without asking.
async fn consent(ctx: &Ctx, mcp: &Arc<Mcp>, title: &str, detail: String) -> Result<(), String> {
    if ctx.app.state::<Arc<AppState>>().library_without_asking() {
        return Ok(());
    }
    if mcp.ask(&ctx.app, &ctx.client, title.into(), detail).await {
        Ok(())
    } else {
        Err("the user did not allow it".into())
    }
}

fn describe(items: &[Item]) -> String {
    items
        .iter()
        .map(|i| {
            let n = i.files.len();
            format!("{} · {} · {} · {} file{}", i.kind.name(), i.name, if i.license.is_empty() { "licence unknown" } else { &i.license }, i.source, if n == 1 { "" } else { "s" })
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
            let host = format!("{}|{}", ctx.client, u.host_str().unwrap_or_default());
            if !allowed_hosts().lock().unwrap_or_else(|e| e.into_inner()).contains(&host) {
                if !mcp.ask(&ctx.app, &ctx.client, "Open this page to capture a component?".into(), url.clone()).await {
                    return Err("the user did not allow opening that page".into());
                }
                allowed_hosts().lock().unwrap_or_else(|e| e.into_inner()).insert(host);
            }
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
            let r = &item.detail["request"];
            if item.kind == Kind::Kit {
                return Err("a kit is made of captures: capture its demos again with capture_component and install the kit with the same name".into());
            }
            if r["fromText"].as_bool().unwrap_or(false) && item.kind != Kind::Reference {
                return Err("this item was installed from pasted text: install the new text with the same name".into());
            }
            let src_text = r["source"].as_str().unwrap_or(&item.source).to_owned();
            let src = source::parse(&src_text).ok_or_else(|| format!("{} has no source to fetch again", item.id))?;
            if !ctx.online_assets() {
                return Err(OFFLINE.into());
            }
            let s2 = src.clone();
            let tree = tokio::task::spawn_blocking(move || fetch_blocking(s2)).await.map_err(|e| e.to_string())??;
            let strs = |k: &str| r[k].as_array().map(|v| v.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect::<Vec<_>>()).unwrap_or_default();
            let text = if item.kind == Kind::Reference {
                // A reference keeps the agent's notes; the README after them is fetched again.
                let body = install::topic_text(&lib, &format!("lib/{}", item.slug)).unwrap_or_default();
                let notes = body.split("\n\n---\n\nFrom ").next().unwrap_or_default().split_once("\n\n").map(|(_, b)| b.to_owned()).unwrap_or_default();
                Some(notes)
            } else {
                None
            };
            let req = Req {
                kind: item.kind,
                name: r["name"].as_str().map(str::to_owned),
                source: src.label(),
                commit: tree.commit.clone(),
                paths: strs("paths"),
                text,
                triggers: strs("triggers"),
                license: r["license"].as_str().map(str::to_owned),
                summary: None,
                patterns: vec![],
            };
            let before = item.commit.clone();
            let items = install_asked(ctx, mcp, Some(tree), req, "Update this library item?").await?;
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
