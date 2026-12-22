// SPDX-License-Identifier: AGPL-3.0-only
//! The `beryl` command line (BUILD §7, from OpenPencil): `tree`, `find`, `query`, `lint` and
//! `export` on a project folder without the app, or against the running app with `--app`.
//! Every command takes `--json`.
//!
//! Offline, a project is read straight from its folder (`<name>.beryl`). Its `query` takes a
//! selector subset (tags, `#id`, `.class`, attributes, descendant and child combinators, lists),
//! its `lint` checks what the document says by itself (text size, contrast between declared
//! colours, missing alt text, empty frames), and it exports HTML, JSX and Tailwind. With `--app`
//! every command goes through the app's MCP server, which renders: the full CSS selector
//! engine, the rendered `analyze` checks, and every export format.

use beryl_core::model::{Kind, NodeData};
use beryl_core::project::Project;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub const COMMANDS: &[&str] = &[
    "tree", "find", "query", "lint", "export", "tokens", "tools", "man", "call", "render", "help", "--help", "-h", "--version", "-V",
];

const HELP: &str = "beryl — Beryl's command line

Usage:
  beryl tree   <project> [--page <name>] [--depth <n>]
  beryl find   <project> [--text <t>] [--name <n>] [--tag <t>] [--style <prop[:value]>]
  beryl query  <project> <selector>
  beryl lint   <project> [--preset recommended|strict|accessibility]   (exit code 2 on errors)
  beryl export <project> [--frame <name|id>] [--format html|jsx|tailwind] [--out <file>]
  beryl tokens <project> [--prefix <p>]          design tokens as CSS custom properties (--json: the list)
  beryl tools  [<query>|<tool>]                  every tool Beryl's server has; a tool's name shows its arguments
  beryl man    [<topic>]                         Beryl's design guides (workflow, direction, layout, type, polish…)
  beryl call   <tool> ['{json}'] [--<arg> <value>…] [--out <file>]   any tool, in the running app
  beryl render [<project>] [--frame <name|id>] [--out <file.png>] [--max-size <px>] [--scale <n>]
  beryl mcp    --client <id>          stdio bridge for MCP clients (see Settings › Connect AI)

<project> is a project folder (…/Name.beryl). With --app, the command runs in the open Beryl
instead: <project> is then a project's name or id, or left out for the project in front, and
export takes every format (png, jpg, webp, avif, svg, pdf, fig, pptx, html, jsx, tailwind…).
call and render always run in the open Beryl. call takes the tool's arguments as one JSON object
or as --name value pairs (a value that reads as JSON is JSON); @file reads an argument from a file
and - from stdin (--html @page.html, or the whole object as @args.json); pictures the tool returns are saved
to --out, or to the temp folder, and their paths printed.

Options:
  --page <name|id>   the page (default: the first)
  --app              ask the running app
  --json             print JSON
  -h, --help         this help
";

struct Args {
    cmd: String,
    pos: Vec<String>,
    opts: HashMap<String, String>,
    flags: Vec<String>,
}

impl Args {
    fn parse(argv: &[String]) -> Args {
        let mut a = Args { cmd: argv.first().cloned().unwrap_or_default(), pos: vec![], opts: HashMap::new(), flags: vec![] };
        let mut it = argv.iter().skip(1).peekable();
        while let Some(x) = it.next() {
            if let Some(name) = x.strip_prefix("--") {
                if matches!(name, "json" | "app") {
                    a.flags.push(name.to_owned());
                } else if let Some((k, v)) = name.split_once('=') {
                    a.opts.insert(k.to_owned(), v.to_owned());
                } else if let Some(v) = it.next() {
                    a.opts.insert(name.to_owned(), v.clone());
                }
            } else {
                a.pos.push(x.clone());
            }
        }
        a
    }
    fn flag(&self, f: &str) -> bool {
        self.flags.iter().any(|x| x == f)
    }
    fn opt(&self, k: &str) -> Option<&str> {
        self.opts.get(k).map(String::as_str)
    }
}

/// Runs a command; returns the process exit code (0 ok, 1 failed, 2 lint found problems).
pub fn run(argv: &[String]) -> i32 {
    let a = Args::parse(argv);
    if matches!(a.cmd.as_str(), "help" | "--help" | "-h") || a.cmd.is_empty() {
        print!("{HELP}");
        return 0;
    }
    if matches!(a.cmd.as_str(), "--version" | "-V") {
        println!("beryl {}", env!("BERYL_VERSION"));
        return 0;
    }
    let json_out = a.flag("json");
    // tools and man read what is built in; call and render need the app; the rest go either way.
    let result = if matches!(a.cmd.as_str(), "tools" | "man") {
        offline(&a)
    } else if a.flag("app") || matches!(a.cmd.as_str(), "call" | "render") {
        app::run(&a)
    } else {
        offline(&a)
    };
    match result {
        Ok((v, text, code)) => {
            if json_out {
                println!("{}", serde_json::to_string_pretty(&v).unwrap_or_default());
            } else {
                print!("{text}");
                if !text.ends_with('\n') && !text.is_empty() {
                    println!();
                }
            }
            code
        }
        Err(e) => {
            if json_out {
                println!("{}", json!({ "error": e }));
            } else {
                eprintln!("beryl {}: {e}", a.cmd);
            }
            1
        }
    }
}

type Outcome = Result<(Value, String, i32), String>;

// ---------- offline ----------

fn open(a: &Args) -> Result<(Project, String, String), String> {
    let path = a.pos.first().ok_or("name a project folder (…/Name.beryl), or add --app to ask the running app")?;
    let dir = PathBuf::from(path);
    let mut p = Project::open(&dir).map_err(|e| format!("{e}"))?;
    let pages = p.pages();
    let page = match a.opt("page") {
        Some(want) => pages
            .iter()
            .find(|pg| pg.id == want || pg.name.eq_ignore_ascii_case(want))
            .ok_or_else(|| format!("no page {want:?} (pages: {})", pages.iter().map(|p| p.name.as_str()).collect::<Vec<_>>().join(", ")))?,
        None => pages.first().ok_or("the project has no pages")?,
    }
    .clone();
    p.page(&page.id).map_err(|e| e.to_string())?;
    let name = p.info().name;
    Ok((p, page.id, format!("{name} › {}", page.name)))
}

fn nodes(p: &mut Project, page: &str) -> Result<HashMap<String, NodeData>, String> {
    Ok(p.page(page).map_err(|e| e.to_string())?.snapshot())
}

fn offline(a: &Args) -> Outcome {
    match a.cmd.as_str() {
        "tree" => {
            let (mut p, page, title) = open(a)?;
            let depth = a.opt("depth").and_then(|d| d.parse().ok()).unwrap_or(4);
            let pg = p.page(&page).map_err(|e| e.to_string())?;
            let mut lines = Vec::new();
            let mut tree = Vec::new();
            for f in pg.frames() {
                for l in pg.tree_summary(&f, depth, 2000) {
                    lines.push(format!("{}{}", "  ".repeat(l.depth as usize), l.line));
                    tree.push(json!({ "depth": l.depth, "line": l.line }));
                }
            }
            Ok((json!({ "page": title, "tree": tree }), format!("{title}\n{}", lines.join("\n")), 0))
        }
        "find" => {
            let (mut p, page, _) = open(a)?;
            let all = nodes(&mut p, &page)?;
            let low = |k: &str| a.opt(k).map(str::to_lowercase);
            let (text, name, tag, style) = (low("text"), low("name"), low("tag"), low("style"));
            if text.is_none() && name.is_none() && tag.is_none() && style.is_none() {
                return Err("say what to find: --text, --name, --tag or --style".into());
            }
            let mut hits: Vec<&NodeData> = all
                .values()
                .filter(|n| text.as_ref().is_none_or(|t| plain(n).to_lowercase().contains(t)))
                .filter(|n| name.as_ref().is_none_or(|t| n.name.as_deref().unwrap_or("").to_lowercase().contains(t)))
                .filter(|n| tag.as_ref().is_none_or(|t| n.tag.eq_ignore_ascii_case(t) || (t == "frame" && n.kind == Kind::Frame)))
                .filter(|n| {
                    style.as_ref().is_none_or(|t| {
                        let (k, v) = t.split_once(':').map(|(k, v)| (k.trim(), Some(v.trim()))).unwrap_or((t.trim(), None));
                        n.style.iter().any(|(sk, sv)| sk.eq_ignore_ascii_case(k) && v.is_none_or(|v| sv.to_lowercase().contains(v)))
                    })
                })
                .collect();
            hits.sort_by(|x, y| (&x.root, &x.order).cmp(&(&y.root, &y.order)));
            let list: Vec<Value> = hits.iter().map(|n| describe(n)).collect();
            let text = hits.iter().map(|n| line(n)).collect::<Vec<_>>().join("\n");
            Ok((json!({ "count": list.len(), "nodes": list }), if text.is_empty() { "No matches.".into() } else { text }, 0))
        }
        "query" => {
            let (mut p, page, _) = open(a)?;
            let sel = a.pos.get(1).ok_or("give a selector, like 'section > h1' or '[data-b-name=Hero] button'")?;
            let parsed = selector::parse(sel)?;
            let all = nodes(&mut p, &page)?;
            let mut hits: Vec<&NodeData> = all.values().filter(|n| parsed.iter().any(|s| s.matches(n, &all))).collect();
            hits.sort_by(|x, y| (&x.root, &x.order).cmp(&(&y.root, &y.order)));
            let list: Vec<Value> = hits.iter().map(|n| describe(n)).collect();
            let text = hits.iter().map(|n| line(n)).collect::<Vec<_>>().join("\n");
            Ok((json!({ "count": list.len(), "nodes": list }), if text.is_empty() { "No matches.".into() } else { text }, 0))
        }
        "lint" => {
            let (mut p, page, title) = open(a)?;
            let all = nodes(&mut p, &page)?;
            let found = lint::check(&all);
            let text = if found.is_empty() {
                format!("{title}: no problems found.")
            } else {
                found.iter().map(|f| format!("{:<8} {:<14} {}  {}", f.level, f.rule, f.node, f.message)).collect::<Vec<_>>().join("\n")
            };
            let errors = found.iter().filter(|f| f.level == "error").count();
            let v = json!({ "page": title, "problems": found.iter().map(|f| json!({"rule": f.rule, "level": f.level, "node": f.node, "message": f.message})).collect::<Vec<_>>() });
            Ok((v, text, if errors > 0 { 2 } else { 0 }))
        }
        "export" => {
            let (mut p, page, _) = open(a)?;
            let fmt_name = a.opt("format").unwrap_or("html");
            let fmt = beryl_core::codegen::Format::parse(fmt_name)
                .ok_or_else(|| format!("{fmt_name} needs the app to render it: open Beryl and add --app (offline: html, jsx, tailwind)"))?;
            let all = nodes(&mut p, &page)?;
            let frames = p.page(&page).map_err(|e| e.to_string())?.frames();
            let frame = match a.opt("frame") {
                Some(w) => frames
                    .iter()
                    .find(|f| *f == w || all.get(*f).and_then(|n| n.name.as_deref()).is_some_and(|n| n.eq_ignore_ascii_case(w)))
                    .ok_or_else(|| format!("no frame {w:?} on this page"))?
                    .clone(),
                None => frames.first().ok_or("the page has no frames")?.clone(),
            };
            let node = all.get(&frame).ok_or("frame not found")?;
            let html = p.html(&page, &frame, false).map_err(|e| e.to_string())?;
            let size = node.frame.map(|b| (b.w, b.h));
            let code = beryl_core::codegen::generate(&html, fmt, node.name.as_deref(), size);
            match a.opt("out") {
                Some(out) => {
                    std::fs::write(out, &code).map_err(|e| format!("cannot write {out}: {e}"))?;
                    Ok((json!({ "frame": frame, "format": fmt_name, "file": out, "bytes": code.len() }), format!("Wrote {out} ({} bytes)", code.len()), 0))
                }
                None => Ok((json!({ "frame": frame, "format": fmt_name, "code": code }), code, 0)),
            }
        }
        "tokens" => {
            let (p, _, _) = open(a)?;
            let prefix = a.opt("prefix").map(|x| format!("{}-", x.trim_end_matches('-'))).unwrap_or_default();
            let tokens = p.tokens();
            let mut light = String::new();
            let mut dark = String::new();
            let mut sorted: Vec<_> = tokens.iter().collect();
            sorted.sort_by(|x, y| x.name.cmp(&y.name));
            for t in &sorted {
                light.push_str(&format!("  --{prefix}{}: {};\n", t.name, t.light));
                if let Some(d) = &t.dark {
                    dark.push_str(&format!("  --{prefix}{}: {d};\n", t.name));
                }
            }
            let mut css = if light.is_empty() { String::from("/* This project has no tokens yet. */\n") } else { format!(":root {{\n{light}}}\n") };
            if !dark.is_empty() {
                css.push_str(&format!("\n[data-theme=\"dark\"] {{\n{dark}}}\n"));
            }
            for m in p.modes() {
                let own: String = sorted.iter().filter_map(|t| t.modes.get(&m.id).map(|v| format!("  --{prefix}{}: {v};\n", t.name))).collect();
                if !own.is_empty() {
                    css.push_str(&format!("\n[data-theme=\"{}\"] {{\n{own}}}\n", m.id));
                }
            }
            let list: Vec<Value> = sorted
                .iter()
                .map(|t| json!({ "name": format!("{prefix}{}", t.name), "light": t.light, "dark": t.dark, "modes": t.modes, "group": t.group, "use": format!("var(--{prefix}{}, {})", t.name, t.light) }))
                .collect();
            Ok((json!({ "tokens": list, "css": css }), css, 0))
        }
        "tools" => {
            let all = crate::mcp::catalogue();
            let q = a.pos.first().map(|q| q.to_ascii_lowercase());
            // A tool's exact name: what it does and every argument.
            if let Some(q) = &q
                && let Some((name, group, read_only, desc, schema)) = all.iter().find(|t| t.0 == q)
            {
                let required: Vec<&str> = schema["required"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
                let mut lines = vec![format!("{name}  ({group}, {})", if *read_only { "reads" } else { "writes" }), String::new(), (*desc).to_owned(), String::new(), "Arguments:".into()];
                for (k, v) in schema["properties"].as_object().into_iter().flatten() {
                    let ty = v["type"].as_str().unwrap_or("any");
                    let req = if required.contains(&k.as_str()) { " (required)" } else { "" };
                    lines.push(format!("  {k:<14} {ty:<8}{req} {}", v["description"].as_str().unwrap_or("")));
                }
                lines.push(String::new());
                lines.push(format!("Run it: beryl call {name} '{{…}}'"));
                return Ok((json!({ "name": name, "group": group, "readOnly": read_only, "description": desc, "schema": schema }), lines.join("\n"), 0));
            }
            let hits: Vec<_> = all
                .iter()
                .filter(|t| q.as_deref().is_none_or(|q| t.0.contains(q) || t.1.contains(q) || t.3.to_ascii_lowercase().contains(q)))
                .collect();
            if hits.is_empty() {
                return Err(format!("no tool matches {:?}; beryl tools lists them all", q.unwrap_or_default()));
            }
            let first = |d: &str| d.split(". ").next().unwrap_or(d).trim_end_matches('.').chars().take(96).collect::<String>();
            let text = hits.iter().map(|t| format!("{:<22} {:<10} {}", t.0, t.1, first(t.3))).collect::<Vec<_>>().join("\n");
            let v: Vec<Value> = hits.iter().map(|t| json!({ "name": t.0, "group": t.1, "readOnly": t.2, "description": t.3 })).collect();
            Ok((json!({ "tools": v }), format!("{text}\n\n{} tools. `beryl tools <name>` shows a tool's arguments.", hits.len()), 0))
        }
        "man" => match a.pos.first() {
            Some(topic) => {
                let text = crate::mcp::guide::topic_with_detail(Some(topic), true)?;
                Ok((json!({ "topic": topic, "text": text }), text, 0))
            }
            None => {
                let names: Vec<&str> = crate::mcp::guide::TOPICS.iter().map(|(n, _)| *n).filter(|n| !n.contains('/')).collect();
                let text = format!(
                    "Beryl's design guides (the ones agents read with canvas_guide). Start with workflow, then direction.\n\n{}\n\nberyl man <topic> prints one; sub-topics read as parent/child (impeccable/polish).",
                    names.join("  ")
                );
                Ok((json!({ "topics": names }), text, 0))
            }
        },
        other => Err(format!("unknown command {other:?}; beryl --help lists them")),
    }
}

fn plain(n: &NodeData) -> String {
    n.text.iter().map(|r| r.text.as_str()).collect()
}

fn describe(n: &NodeData) -> Value {
    let t = plain(n);
    json!({ "id": n.id, "tag": n.tag, "name": n.name, "frame": n.root, "text": (!t.is_empty()).then_some(t) })
}

fn line(n: &NodeData) -> String {
    let mut s = format!("{} <{}>", n.id, n.tag);
    if let Some(name) = &n.name {
        s.push_str(&format!(" {name:?}"));
    }
    let t = plain(n);
    if !t.is_empty() {
        let short: String = t.chars().take(60).collect();
        s.push_str(&format!(" “{short}”"));
    }
    s
}

/// A selector subset for offline `query`.
mod selector {
    use super::*;

    #[derive(Debug, Default)]
    struct Compound {
        tag: Option<String>,
        id: Option<String>,
        classes: Vec<String>,
        attrs: Vec<(String, Option<(char, String)>)>,
    }

    #[derive(Debug)]
    pub struct Selector {
        /// Compounds right to left, each with the combinator to the one before it (`' '` or `'>'`).
        parts: Vec<(Compound, char)>,
    }

    pub fn parse(src: &str) -> Result<Vec<Selector>, String> {
        src.split(',').map(|s| one(s.trim())).collect()
    }

    fn one(src: &str) -> Result<Selector, String> {
        if src.is_empty() {
            return Err("empty selector".into());
        }
        let spaced = src.replace('>', " > ");
        let mut parts = Vec::new();
        let mut comb = ' ';
        for tok in spaced.split_whitespace() {
            if tok == ">" {
                comb = '>';
                continue;
            }
            parts.push((compound(tok)?, comb));
            comb = ' ';
        }
        parts.reverse();
        Ok(Selector { parts })
    }

    fn compound(tok: &str) -> Result<Compound, String> {
        let mut c = Compound::default();
        let mut rest = tok;
        let take = |s: &str| -> (String, usize) {
            let end = s.find(['.', '#', '[', ':']).unwrap_or(s.len());
            (s[..end].to_owned(), end)
        };
        let (tag, n) = take(rest);
        if !tag.is_empty() && tag != "*" {
            c.tag = Some(tag.to_lowercase());
        }
        rest = &rest[n..];
        while let Some(ch) = rest.chars().next() {
            match ch {
                '#' | '.' => {
                    let (v, n) = take(&rest[1..]);
                    if ch == '#' { c.id = Some(v) } else { c.classes.push(v) }
                    rest = &rest[1 + n..];
                }
                '[' => {
                    let end = rest.find(']').ok_or_else(|| format!("unclosed [ in {tok}"))?;
                    let body = &rest[1..end];
                    let attr = match body.find(['=', '*', '^', '$', '~']) {
                        Some(i) => {
                            let (k, v) = body.split_at(i);
                            let (op, v) = match v.strip_prefix('=') {
                                Some(rest) => ('=', rest),
                                None => (v.chars().next().unwrap_or('='), v.get(2..).unwrap_or("")),
                            };
                            (k.trim().to_lowercase(), Some((op, v.trim().trim_matches(['"', '\'']).to_owned())))
                        }
                        None => (body.trim().to_lowercase(), None),
                    };
                    c.attrs.push(attr);
                    rest = &rest[end + 1..];
                }
                _ => return Err(format!("{tok}: offline queries take tags, #id, .class and [attributes]; add --app for full CSS")),
            }
        }
        Ok(c)
    }

    fn attr<'a>(n: &'a NodeData, k: &str) -> Option<std::borrow::Cow<'a, str>> {
        match k {
            "data-b-name" => n.name.as_deref().map(Into::into),
            "data-b-id" | "id" if k == "data-b-id" => Some(n.id.as_str().into()),
            "style" => Some(n.style.iter().map(|(a, b)| format!("{a}: {b}")).collect::<Vec<_>>().join("; ").into()),
            "role" if n.role.is_some() => n.role.as_deref().map(Into::into),
            _ => n.attrs.iter().find(|(a, _)| a.eq_ignore_ascii_case(k)).map(|(_, v)| v.as_str().into()),
        }
    }

    fn fits(c: &Compound, n: &NodeData) -> bool {
        c.tag.as_ref().is_none_or(|t| n.tag.eq_ignore_ascii_case(t))
            && c.id.as_ref().is_none_or(|i| &n.id == i || attr(n, "id").is_some_and(|v| v == i.as_str()))
            && c.classes.iter().all(|cl| attr(n, "class").is_some_and(|v| v.split_whitespace().any(|x| x == cl)))
            && c.attrs.iter().all(|(k, test)| match (attr(n, k), test) {
                (None, _) => false,
                (Some(_), None) => true,
                (Some(v), Some(('=', w))) => v == w.as_str(),
                (Some(v), Some(('*', w))) => v.contains(w.as_str()),
                (Some(v), Some(('^', w))) => v.starts_with(w.as_str()),
                (Some(v), Some(('$', w))) => v.ends_with(w.as_str()),
                (Some(v), Some(('~', w))) => v.split_whitespace().any(|x| x == w),
                _ => false,
            })
    }

    impl Selector {
        pub fn matches(&self, n: &NodeData, all: &HashMap<String, NodeData>) -> bool {
            self.from(0, n, all)
        }
        fn from(&self, i: usize, n: &NodeData, all: &HashMap<String, NodeData>) -> bool {
            let (c, comb) = &self.parts[i];
            if !fits(c, n) {
                return false;
            }
            if i + 1 == self.parts.len() {
                return true;
            }
            let mut up = n.parent.as_ref().and_then(|p| all.get(p));
            while let Some(a) = up {
                if self.from(i + 1, a, all) {
                    return true;
                }
                if *comb == '>' {
                    return false;
                }
                up = a.parent.as_ref().and_then(|p| all.get(p));
            }
            false
        }
    }
}

/// What a document says by itself, checked without rendering.
mod lint {
    use super::*;

    pub struct Finding {
        pub rule: &'static str,
        pub level: &'static str,
        pub node: String,
        pub message: String,
    }

    /// A style a node inherits: its own, else the nearest ancestor's.
    fn inherited<'a>(n: &'a NodeData, all: &'a HashMap<String, NodeData>, k: &str) -> Option<&'a str> {
        let mut cur = Some(n);
        while let Some(x) = cur {
            if let Some((_, v)) = x.style.iter().find(|(a, _)| a == k) {
                return Some(v);
            }
            cur = x.parent.as_ref().and_then(|p| all.get(p));
        }
        None
    }

    /// The nearest opaque background behind a node, from declared colours.
    fn backdrop<'a>(n: &'a NodeData, all: &'a HashMap<String, NodeData>) -> Option<&'a str> {
        let mut cur = Some(n);
        while let Some(x) = cur {
            for k in ["background-color", "background"] {
                if let Some((_, v)) = x.style.iter().find(|(a, _)| a == k) {
                    let v = v.trim();
                    if let Some(c) = beryl_core::scene::parse_color(v) {
                        return (c[3] >= 0.99).then_some(v);
                    }
                    // A gradient, image or token: Beryl cannot tell offline.
                    return None;
                }
            }
            cur = x.parent.as_ref().and_then(|p| all.get(p));
        }
        None
    }

    /// The font size a node gets: `font-size`, or the size in a `font` shorthand, nearest first.
    fn font_size(n: &NodeData, all: &HashMap<String, NodeData>) -> Option<f64> {
        let mut cur = Some(n);
        while let Some(x) = cur {
            if let Some((_, v)) = x.style.iter().find(|(a, _)| a == "font-size") {
                return px(v);
            }
            if let Some((_, v)) = x.style.iter().find(|(a, _)| a == "font") {
                return v.split_whitespace().find_map(|t| px(t.split('/').next().unwrap_or(t)));
            }
            cur = x.parent.as_ref().and_then(|p| all.get(p));
        }
        None
    }

    fn px(v: &str) -> Option<f64> {
        v.trim().strip_suffix("px").and_then(|n| n.trim().parse().ok())
    }

    pub fn check(all: &HashMap<String, NodeData>) -> Vec<Finding> {
        let mut out = Vec::new();
        let mut ids: Vec<&String> = all.keys().collect();
        ids.sort_by(|a, b| (&all[*a].root, &all[*a].order).cmp(&(&all[*b].root, &all[*b].order)));
        for id in ids {
            let n = &all[id];
            if n.hidden {
                continue;
            }
            if n.kind == Kind::Frame && !all.values().any(|c| c.parent.as_deref() == Some(id)) {
                out.push(Finding { rule: "empty-frame", level: "warning", node: id.clone(), message: "the frame is empty".into() });
            }
            if n.tag == "img" && !n.attrs.iter().any(|(k, v)| k == "alt" && !v.trim().is_empty()) && !n.attrs.iter().any(|(k, v)| k == "role" && v == "presentation") {
                out.push(Finding { rule: "img-alt", level: "error", node: id.clone(), message: "image without alt text".into() });
            }
            if plain(n).trim().is_empty() {
                continue;
            }
            let size = font_size(n, all).unwrap_or(16.0);
            if size < 12.0 {
                out.push(Finding { rule: "tiny-text", level: "warning", node: id.clone(), message: format!("text at {size}px; 12px is the smallest that reads well") });
            }
            if let (Some(fg), Some(bg)) = (inherited(n, all, "color"), backdrop(n, all))
                && let Some(c) = beryl_core::scene::parse_color(fg)
                && c[3] >= 0.99
            {
                let weight = inherited(n, all, "font-weight").and_then(|w| w.trim().parse::<f64>().ok()).unwrap_or(400.0);
                let large = size >= 24.0 || (size >= 18.66 && weight >= 700.0);
                let need = if large { 3.0 } else { 4.5 };
                let ratio = beryl_core::taste::contrast(fg, bg);
                if ratio < need {
                    out.push(Finding {
                        rule: "contrast",
                        level: "error",
                        node: id.clone(),
                        message: format!("{fg} on {bg} is {ratio:.2}:1; needs {need}:1"),
                    });
                }
            }
        }
        out
    }
}

// ---------- against the running app ----------

mod app {
    use super::*;

    fn config_dir(a: &Args) -> Result<PathBuf, String> {
        if let Some(d) = a.opt("config-dir") {
            return Ok(PathBuf::from(d));
        }
        if let Some(d) = std::env::var_os("BERYL_DATA_DIR") {
            return Ok(PathBuf::from(d));
        }
        let base = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| Path::new(&h).join(".config")))
            .ok_or("cannot find the config folder")?;
        Ok(base.join("app.beryl.desktop"))
    }

    struct Client {
        url: String,
        token: String,
        session: Option<String>,
        agent: ureq::Agent,
        next: u32,
    }

    impl Client {
        fn connect(a: &Args) -> Result<Client, String> {
            let dir = config_dir(a)?;
            let disc = std::fs::read_to_string(crate::mcp::shim::discovery_file(&dir)).map_err(|_| "Beryl is not running: open it, or drop --app to read the project folder")?;
            let url = serde_json::from_str::<Value>(&disc).map_err(|e| e.to_string())?["url"].as_str().ok_or("Beryl's address is missing: restart it")?.to_owned();
            let saved: HashMap<String, String> = std::fs::read_to_string(dir.join("mcp-clients.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
            let token = saved.get(crate::mcp::CLI_CLIENT).cloned().ok_or("this Beryl has no key for the command line yet: update and restart it")?;
            let agent = ureq::Agent::config_builder().http_status_as_error(false).build().new_agent();
            let mut c = Client { url, token, session: None, agent, next: 1 };
            c.rpc("initialize", json!({ "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "beryl-cli", "version": env!("BERYL_VERSION") } }))?;
            c.notify("notifications/initialized")?;
            Ok(c)
        }

        fn post(&mut self, body: Value) -> Result<Option<Value>, String> {
            let mut req = self
                .agent
                .post(&self.url)
                .header("content-type", "application/json")
                .header("accept", "application/json, text/event-stream")
                .header("authorization", &format!("Bearer {}", self.token));
            if let Some(s) = &self.session {
                req = req.header("mcp-session-id", s);
            }
            let mut res = req.send(body.to_string().as_str()).map_err(|e| format!("Beryl did not answer ({e})"))?;
            if let Some(s) = res.headers().get("mcp-session-id").and_then(|v| v.to_str().ok()) {
                self.session = Some(s.to_owned());
            }
            if res.status().as_u16() == 401 {
                return Err("Beryl refused the command line's key: restart Beryl".into());
            }
            let sse = res.headers().get("content-type").and_then(|v| v.to_str().ok()).is_some_and(|c| c.contains("event-stream"));
            let text = res.body_mut().read_to_string().map_err(|e| e.to_string())?;
            let msg = if sse {
                text.lines().filter_map(|l| l.strip_prefix("data:")).map(str::trim).rfind(|d| d.starts_with('{')).map(str::to_owned)
            } else {
                Some(text).filter(|t| !t.trim().is_empty())
            };
            msg.map(|m| serde_json::from_str(&m).map_err(|e| e.to_string())).transpose()
        }

        fn rpc(&mut self, method: &str, params: Value) -> Result<Value, String> {
            let id = self.next;
            self.next += 1;
            let v = self.post(json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }))?.ok_or("Beryl sent no reply")?;
            if let Some(e) = v.get("error") {
                return Err(e["message"].as_str().unwrap_or("error").to_owned());
            }
            Ok(v["result"].clone())
        }

        fn notify(&mut self, method: &str) -> Result<(), String> {
            self.post(json!({ "jsonrpc": "2.0", "method": method }))?;
            Ok(())
        }

        /// Calls a tool; returns its whole reply (text and pictures), errors included.
        fn call(&mut self, name: &str, args: Value) -> Result<Value, String> {
            self.rpc("tools/call", json!({ "name": name, "arguments": args }))
        }

        /// Calls a tool; returns its text, or an error when the tool failed.
        fn tool(&mut self, name: &str, args: Value) -> Result<String, String> {
            let r = self.rpc("tools/call", json!({ "name": name, "arguments": args }))?;
            let text: String = r["content"].as_array().map(|c| c.iter().filter_map(|b| b["text"].as_str()).collect::<Vec<_>>().join("\n")).unwrap_or_default();
            if r["isError"].as_bool() == Some(true) {
                return Err(text);
            }
            Ok(text)
        }
    }

    fn as_value(text: &str) -> Value {
        serde_json::from_str(text).unwrap_or_else(|_| Value::String(text.to_owned()))
    }

    pub fn run(a: &Args) -> Outcome {
        let mut c = Client::connect(a)?;
        let mut target = serde_json::Map::new();
        // `call` takes its tool's own arguments (a project among them); the others name the project first.
        if let Some(p) = a.pos.first().filter(|_| a.cmd != "call" && (a.cmd != "query" || a.pos.len() > 1)) {
            target.insert("project".into(), json!(p));
        }
        if let Some(p) = a.opt("page") {
            target.insert("page".into(), json!(p));
        }
        let with = |extra: Value| -> Value {
            let mut m = target.clone();
            if let Value::Object(e) = extra {
                m.extend(e);
            }
            Value::Object(m)
        };
        let frames = |c: &mut Client| -> Result<Vec<(String, String)>, String> {
            let t = c.tool("get_tree_summary", with(json!({ "depth": 0 })))?;
            Ok(t.lines()
                // `frame <name> #<id> <w>×<h> at x,y rev n`
                .filter_map(|l| {
                    let l = l.trim().strip_prefix("frame ")?;
                    let (name, rest) = l.split_once(" #")?;
                    let id = rest.split_whitespace().next()?.to_owned();
                    Some((id, name.trim().to_owned()))
                })
                .collect())
        };
        match a.cmd.as_str() {
            "tree" => {
                let depth = a.opt("depth").and_then(|d| d.parse::<u32>().ok()).unwrap_or(4);
                let mut out = Vec::new();
                for (f, _) in frames(&mut c)? {
                    out.push(c.tool("get_tree_summary", with(json!({ "id": f, "depth": depth })))?);
                }
                let text = out.join("\n");
                Ok((json!({ "tree": text }), text, 0))
            }
            "find" => {
                let mut args = json!({});
                for k in ["text", "name", "tag", "style", "role", "frame"] {
                    if let Some(v) = a.opt(k) {
                        args[k] = json!(v);
                    }
                }
                let t = c.tool("find_nodes", with(args))?;
                let v = as_value(&t);
                let text = v["nodes"].as_array().map(|n| n.iter().filter_map(Value::as_str).collect::<Vec<_>>().join("\n")).unwrap_or(t);
                Ok((v, text, 0))
            }
            "query" => {
                let sel = a.pos.last().ok_or("give a selector")?;
                let t = c.tool("query_nodes", with(json!({ "selector": sel })))?;
                let v = as_value(&t);
                Ok((v.clone(), serde_json::to_string_pretty(&v).unwrap_or(t), 0))
            }
            "lint" => {
                let mut results = Vec::new();
                let mut lines = Vec::new();
                let mut errors = 0;
                for (f, name) in frames(&mut c)? {
                    let mut args = json!({ "id": f });
                    if let Some(p) = a.opt("preset") {
                        args["preset"] = json!(p);
                    }
                    let r = as_value(&c.tool("lint", with(args))?);
                    errors += r["counts"]["error"].as_u64().unwrap_or(0);
                    lines.push(format!("{name} #{f}: {} errors, {} warnings", r["counts"]["error"], r["counts"]["warning"]));
                    for x in r["findings"].as_array().into_iter().flatten() {
                        let s = |k: &str| x[k].as_str().unwrap_or("").to_owned();
                        lines.push(format!("  {:<8} {:<16} {}  {}", s("severity"), s("rule"), s("id"), s("message")));
                    }
                    results.push(json!({ "frame": f, "name": name, "result": r }));
                }
                Ok((json!({ "frames": results }), lines.join("
"), if errors > 0 { 2 } else { 0 }))
            }
            "export" => {
                let fs = frames(&mut c)?;
                let frame = match a.opt("frame") {
                    Some(w) => fs.iter().find(|(id, name)| id == w || name.eq_ignore_ascii_case(w)).map(|(id, _)| id.clone()).ok_or_else(|| format!("no frame {w:?}"))?,
                    None => fs.first().map(|(id, _)| id.clone()).ok_or("the page has no frames")?,
                };
                let mut args = json!({ "ids": [frame], "format": a.opt("format").unwrap_or("png") });
                if let Some(o) = a.opt("out") {
                    // The app asks before writing outside its exports folder.
                    args["path"] = json!(std::fs::canonicalize(Path::new(o).parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."))).map(|d| d.join(Path::new(o).file_name().unwrap_or_default())).unwrap_or_else(|_| PathBuf::from(o)).display().to_string());
                }
                let t = c.tool("export", with(args))?;
                let v = as_value(&t);
                Ok((v, t, 0))
            }
            "call" => {
                let name = a.pos.first().ok_or("name a tool: beryl tools lists them")?;
                let mut args = match a.pos.get(1) {
                    Some(j) => serde_json::from_str::<Value>(&arg_text(j)?).map_err(|e| format!("the arguments are not a JSON object: {e}"))?,
                    None => json!({}),
                };
                if !args.is_object() {
                    return Err("the arguments must be a JSON object".into());
                }
                for (k, v) in &a.opts {
                    if matches!(k.as_str(), "out" | "config-dir") {
                        continue;
                    }
                    // `--html @page.html` is the file's text, whole: a page is longer than a command line may be.
                    args[k] = if v.starts_with('@') || v == "-" { json!(arg_text(v)?) } else { serde_json::from_str(v).unwrap_or_else(|_| json!(v)) };
                }
                let r = c.call(name, args)?;
                let (text, files) = save_pictures(&r, a.opt("out"), name)?;
                let failed = r["isError"].as_bool() == Some(true);
                let shown = [text.clone(), files.iter().map(|f| format!("Saved {f}")).collect::<Vec<_>>().join("\n")].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join("\n");
                if failed {
                    return Err(shown);
                }
                Ok((json!({ "result": as_value(&text), "files": files }), shown, 0))
            }
            "render" => {
                let t = c.tool("get_tree_summary", with(json!({ "depth": 0 })))?;
                // `frame <name> #<id> <w>×<h> at x,y rev n`
                let fs: Vec<(String, String, f64, f64)> = t
                    .lines()
                    .filter_map(|l| {
                        let l = l.trim().strip_prefix("frame ")?;
                        let (name, rest) = l.split_once(" #")?;
                        let mut it = rest.split_whitespace();
                        let id = it.next()?.to_owned();
                        let (w, h) = it.next()?.split_once('×')?;
                        Some((id, name.trim().to_owned(), w.parse().ok()?, h.parse().ok()?))
                    })
                    .collect();
                let (id, name, w, h) = match a.opt("frame") {
                    Some(want) => fs.iter().find(|f| f.0 == want || f.1.eq_ignore_ascii_case(want)).cloned().ok_or_else(|| format!("no frame {want:?} (frames: {})", fs.iter().map(|f| f.1.as_str()).collect::<Vec<_>>().join(", ")))?,
                    None => fs.first().cloned().ok_or("the page has no frames")?,
                };
                let scale = match (a.opt("scale"), a.opt("max-size")) {
                    (Some(s), _) => s.parse::<f64>().map_err(|_| "--scale takes a number")?,
                    (None, Some(m)) => (m.parse::<f64>().map_err(|_| "--max-size takes pixels")? / w.max(h)).min(4.0),
                    (None, None) => 1.0,
                };
                let r = c.call("get_screenshot", with(json!({ "id": id, "scale": scale })))?;
                if r["isError"].as_bool() == Some(true) {
                    return Err(save_pictures(&r, None, "render")?.0);
                }
                let fallback = format!("{}.png", name.chars().map(|ch| if ch.is_alphanumeric() || ch == '-' { ch } else { '-' }).collect::<String>());
                let (_, files) = save_pictures(&r, Some(a.opt("out").unwrap_or(&fallback)), "render")?;
                let file = files.first().ok_or("Beryl sent no picture")?;
                let (pw, ph) = ((w * scale).round(), (h * scale).round());
                Ok((json!({ "frame": id, "name": name, "file": file, "width": pw, "height": ph, "scale": scale }), format!("{name} #{id} → {file} ({pw}×{ph})"), 0))
            }
            other => Err(format!("unknown command {other:?}; beryl --help lists them")),
        }
    }

    /// An argument as given, or read from where it points: `@file` is the file's text, `-` is stdin.
    /// Windows caps a command line at 32 K characters, and a frame's HTML is often longer.
    fn arg_text(v: &str) -> Result<String, String> {
        if v == "-" {
            let mut s = String::new();
            std::io::Read::read_to_string(&mut std::io::stdin(), &mut s).map_err(|e| format!("cannot read stdin: {e}"))?;
            return Ok(s);
        }
        match v.strip_prefix('@') {
            Some(path) => std::fs::read_to_string(path).map_err(|e| format!("cannot read {path}: {e}")),
            None => Ok(v.to_owned()),
        }
    }

    /// The text of a tool's reply, and its pictures written to files: `out` names the first
    /// (`-2`, `-3` … the rest), else they go to the temp folder.
    fn save_pictures(r: &Value, out: Option<&str>, tool: &str) -> Result<(String, Vec<String>), String> {
        use base64::Engine as _;
        let blocks = r["content"].as_array().cloned().unwrap_or_default();
        let text = blocks.iter().filter_map(|b| b["text"].as_str()).collect::<Vec<_>>().join("\n");
        let mut files = Vec::new();
        for (i, b) in blocks.iter().filter(|b| b["type"] == "image").enumerate() {
            let bytes = base64::engine::general_purpose::STANDARD.decode(b["data"].as_str().unwrap_or("")).map_err(|e| e.to_string())?;
            let ext = match b["mimeType"].as_str() {
                Some("image/jpeg") => "jpg",
                Some("image/webp") => "webp",
                _ => "png",
            };
            let path = match out {
                Some(o) if i == 0 => PathBuf::from(o),
                Some(o) => {
                    let p = Path::new(o);
                    p.with_file_name(format!("{}-{}.{}", p.file_stem().and_then(|s| s.to_str()).unwrap_or("picture"), i + 1, p.extension().and_then(|s| s.to_str()).unwrap_or(ext)))
                }
                None => std::env::temp_dir().join(format!("beryl-{tool}-{}-{}.{ext}", std::process::id(), i + 1)),
            };
            std::fs::write(&path, bytes).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
            files.push(path.display().to_string());
        }
        Ok((text, files))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use beryl_core::model::Run;

    fn node(id: &str, tag: &str, parent: Option<&str>, style: &[(&str, &str)]) -> NodeData {
        let mut n = NodeData::new(id, if parent.is_none() { Kind::Frame } else { Kind::El }, tag);
        n.parent = parent.map(Into::into);
        n.root = Some("f".into());
        n.order = id.into();
        n.style = style.iter().map(|(a, b)| ((*a).into(), (*b).into())).collect();
        n
    }

    fn doc() -> HashMap<String, NodeData> {
        let mut f = node("f", "div", None, &[("background", "#ffffff")]);
        f.name = Some("Home".into());
        let mut s = node("s", "section", Some("f"), &[]);
        s.attrs = vec![("class".into(), "hero wide".into())];
        s.name = Some("Hero".into());
        let mut h = node("h", "h1", Some("s"), &[("color", "#cccccc")]);
        h.text = vec![Run { text: "Hello".into(), ..Default::default() }];
        let mut p = node("p", "p", Some("s"), &[("font", "400 10px/14px Inter"), ("color", "#111111")]);
        p.text = vec![Run { text: "Small print".into(), ..Default::default() }];
        let img = node("i", "img", Some("f"), &[]);
        [f, s, h, p, img].into_iter().map(|n| (n.id.clone(), n)).collect()
    }

    #[test]
    fn offline_selectors_match_tags_classes_attributes_and_combinators() {
        let all = doc();
        let q = |s: &str| {
            let sel = selector::parse(s).unwrap();
            let mut v: Vec<String> = all.values().filter(|n| sel.iter().any(|x| x.matches(n, &all))).map(|n| n.id.clone()).collect();
            v.sort();
            v
        };
        assert_eq!(q("section > h1"), vec!["h"]);
        assert_eq!(q("div h1"), vec!["h"]);
        assert_eq!(q("div > h1"), Vec::<String>::new());
        assert_eq!(q(".hero p"), vec!["p"]);
        assert_eq!(q("[data-b-name=Hero] *"), vec!["h", "p"]);
        assert_eq!(q("h1, img"), vec!["h", "i"]);
        assert_eq!(q("[style*=10px]"), vec!["p"]);
        assert!(selector::parse("a:hover").is_err());
    }

    #[test]
    fn offline_lint_finds_contrast_tiny_text_and_missing_alt() {
        let found = lint::check(&doc());
        let rules: Vec<(&str, &str)> = found.iter().map(|f| (f.rule, f.node.as_str())).collect();
        assert!(rules.contains(&("contrast", "h")), "{rules:?}");
        assert!(rules.contains(&("tiny-text", "p")), "{rules:?}");
        assert!(rules.contains(&("img-alt", "i")), "{rules:?}");
        assert!(!rules.iter().any(|(r, n)| *r == "contrast" && *n == "p"), "dark on white passes");
    }

    #[test]
    fn tools_and_man_answer_without_the_app() {
        let run = |argv: &[&str]| offline(&Args::parse(&argv.iter().map(|x| (*x).to_owned()).collect::<Vec<_>>()));
        let (v, text, code) = run(&["tools"]).unwrap();
        assert_eq!(code, 0);
        assert!(v["tools"].as_array().unwrap().len() > 40, "every tool is listed");
        assert!(text.contains("get_screenshot"), "{text}");
        let (v, text, _) = run(&["tools", "get_screenshot"]).unwrap();
        assert_eq!(v["schema"]["required"][0], "id");
        assert!(text.contains("(required)") && text.contains("beryl call get_screenshot"), "{text}");
        let (v, _, _) = run(&["tools", "screenshot"]).unwrap();
        assert!(v["tools"].as_array().unwrap().iter().all(|t| t["name"].as_str().unwrap().contains("screenshot") || t["description"].as_str().unwrap().to_lowercase().contains("screenshot")));
        assert!(run(&["tools", "zzzz-nothing"]).is_err());
        let (v, _, _) = run(&["man"]).unwrap();
        assert!(v["topics"].as_array().unwrap().iter().any(|t| t == "polish"));
        let (_, text, _) = run(&["man", "polish"]).unwrap();
        assert!(text.starts_with("# Polish"), "{text}");
        assert!(run(&["man", "nope-topic"]).is_err());
    }

    #[test]
    fn arguments_split_into_positionals_options_and_flags() {
        let a = Args::parse(&["find".into(), "X.beryl".into(), "--text".into(), "Buy".into(), "--json".into(), "--page=Two".into()]);
        assert_eq!((a.cmd.as_str(), a.pos.as_slice(), a.opt("text"), a.opt("page"), a.flag("json")), ("find", &["X.beryl".to_owned()][..], Some("Buy"), Some("Two"), true));
    }
}
