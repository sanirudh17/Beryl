// SPDX-License-Identifier: AGPL-3.0-only
//! Linked repo (step 12, D-167): what a local code repo holds that a designer needs. Its design
//! tokens (CSS custom properties, Tailwind v4 `@theme`, `tailwind.config.*` theme objects, JSON
//! token files) and its components with their props (React, Vue, Svelte). Read-only: nothing here
//! writes to the repo. The link itself is per machine (app.db), never synced.

use crate::design::TokenKind;
use regex::Regex;
use serde::{Deserialize, Serialize};
use specta::Type;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// A project's link to a repo on this machine.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", default)]
pub struct RepoLink {
    pub path: String,
    /// The command that starts the app's dev server (editable; run only with consent).
    pub dev_command: Option<String>,
    /// Where the running app is served, once known.
    pub dev_url: Option<String>,
    /// The user allowed Beryl to run `dev_command`.
    pub allow_dev: bool,
    /// The user allowed agent turns to change files in the repo (push to code).
    pub allow_write: bool,
    /// Frames follow their files in the repo, and the files follow them (D-261).
    pub live_files: bool,
    #[specta(type = f64)]
    pub linked: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct RepoToken {
    /// The custom property's name without `--` (`color-brand-500`), as code uses it.
    pub name: String,
    pub value: String,
    pub dark: Option<String>,
    pub kind: TokenKind,
    /// `path:line` it came from.
    pub source: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct RepoProp {
    pub name: String,
    /// The declared type, or the options of a variant (`'default' | 'outline'`).
    pub ty: String,
    pub optional: bool,
    pub default: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct RepoComponent {
    pub name: String,
    /// Relative to the repo root, with `/`.
    pub path: String,
    /// `default` or the named export.
    pub export: String,
    pub framework: String,
    pub props: Vec<RepoProp>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct RepoScan {
    pub root: String,
    pub name: Option<String>,
    /// react, next, vue, nuxt, svelte, sveltekit, solid, astro.
    pub frameworks: Vec<String>,
    /// tailwind-v3, tailwind-v4, css-modules, sass.
    pub styling: Vec<String>,
    /// package.json scripts that start a server: [name, command].
    pub dev_scripts: Vec<(String, String)>,
    /// The package manager the lockfile names (pnpm, yarn, bun, npm).
    pub package_manager: Option<String>,
    pub tokens: Vec<RepoToken>,
    pub components: Vec<RepoComponent>,
    #[specta(type = f64)]
    pub files: u32,
    /// The scan stopped at its file limit.
    pub truncated: bool,
}

const SKIP_DIRS: &[&str] = &[
    "node_modules", "dist", "build", "out", "target", "coverage", "vendor", "storybook-static", "public",
];
const MAX_FILES: u32 = 6000;
const MAX_BYTES: u64 = 512 * 1024;

/// The files a scan reads, relative to `root`: source and style files, skipping build output,
/// dependencies and hidden folders.
pub fn walk(root: &Path) -> (Vec<PathBuf>, bool) {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    let mut truncated = false;
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        let mut entries: Vec<_> = rd.filter_map(|e| e.ok()).collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            let name = e.file_name().to_string_lossy().into_owned();
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_symlink() {
                continue;
            }
            if ft.is_dir() {
                if !name.starts_with('.') && !name.starts_with('_') && !SKIP_DIRS.contains(&name.as_str()) {
                    stack.push(e.path());
                }
                continue;
            }
            let ext = name.rsplit('.').next().unwrap_or("");
            // Only what a scan reads: components, styles, token files and Tailwind configs.
            let wanted = match ext {
                "tsx" | "jsx" | "vue" | "svelte" | "css" | "scss" => true,
                "json" => name.ends_with("tokens.json"),
                "js" | "ts" | "mjs" | "cjs" => name.starts_with("tailwind.config."),
                _ => false,
            };
            if !wanted || e.metadata().map(|m| m.len() > MAX_BYTES).unwrap_or(true) {
                continue;
            }
            if out.len() as u32 >= MAX_FILES {
                truncated = true;
                return (out, truncated);
            }
            out.push(e.path());
        }
    }
    (out, truncated)
}

pub fn rel(root: &Path, p: &Path) -> String {
    p.strip_prefix(root).unwrap_or(p).to_string_lossy().replace('\\', "/")
}

/// Scans a repo: package facts, tokens and components.
pub fn scan(root: &Path) -> Result<RepoScan, String> {
    if !root.is_dir() {
        return Err(format!("{} is not a folder", root.display()));
    }
    let (files, truncated) = walk(root);
    let mut s = RepoScan { root: root.to_string_lossy().into_owned(), truncated, files: files.len() as u32, ..Default::default() };
    package_facts(root, &mut s);
    let mut tokens: BTreeMap<String, RepoToken> = BTreeMap::new();
    for f in &files {
        let r = rel(root, f);
        let name = f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let ext = name.rsplit('.').next().unwrap_or("");
        let Ok(text) = std::fs::read_to_string(f) else { continue };
        match ext {
            "css" | "scss" => {
                if ext == "scss" && !s.styling.iter().any(|x| x == "sass") {
                    s.styling.push("sass".into());
                }
                if name.ends_with(".module.css") && !s.styling.iter().any(|x| x == "css-modules") {
                    s.styling.push("css-modules".into());
                }
                for t in css_tokens(&text, &r) {
                    merge(&mut tokens, t);
                }
            }
            "json" if name.ends_with("tokens.json") || name == "design-tokens.json" => {
                for t in json_tokens(&text, &r) {
                    merge(&mut tokens, t);
                }
            }
            "js" | "ts" | "mjs" | "cjs" if name.starts_with("tailwind.config.") => {
                for t in tailwind_config_tokens(&text, &r) {
                    merge(&mut tokens, t);
                }
            }
            "tsx" | "jsx" | "vue" | "svelte" => {
                if r.contains(".test.") || r.contains(".spec.") || r.contains(".stories.") {
                    continue;
                }
                s.components.extend(components_in(&text, &r, ext));
            }
            _ => {}
        }
    }
    s.tokens = tokens.into_values().collect();
    resolve_vars(&mut s.tokens);
    s.components.sort_by(|a, b| a.name.cmp(&b.name).then(a.path.cmp(&b.path)));
    s.components.truncate(500);
    Ok(s)
}

fn merge(map: &mut BTreeMap<String, RepoToken>, t: RepoToken) {
    match map.get_mut(&t.name) {
        Some(old) => {
            if t.dark.is_some() && t.value.is_empty() {
                old.dark = t.dark;
            } else if old.value.is_empty() {
                old.value = t.value;
                old.source = t.source;
                old.kind = t.kind;
            }
        }
        None => {
            map.insert(t.name.clone(), t);
        }
    }
}

fn package_facts(root: &Path, s: &mut RepoScan) {
    for (lock, pm) in [("pnpm-lock.yaml", "pnpm"), ("yarn.lock", "yarn"), ("bun.lockb", "bun"), ("bun.lock", "bun"), ("package-lock.json", "npm")] {
        if root.join(lock).exists() {
            s.package_manager = Some(pm.into());
            break;
        }
    }
    let Ok(text) = std::fs::read_to_string(root.join("package.json")) else { return };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else { return };
    s.name = v.get("name").and_then(|n| n.as_str()).map(str::to_owned);
    // Corepack's `packageManager: "pnpm@10.0.0"` when no lockfile says.
    if s.package_manager.is_none()
        && let Some(pm) = v.get("packageManager").and_then(|p| p.as_str()).and_then(|p| p.split('@').next())
        && matches!(pm, "pnpm" | "yarn" | "bun" | "npm")
    {
        s.package_manager = Some(pm.to_owned());
    }
    let dep = |n: &str| -> Option<String> {
        ["dependencies", "devDependencies", "peerDependencies"]
            .iter()
            .find_map(|k| v.get(k).and_then(|d| d.get(n)).and_then(|x| x.as_str()).map(str::to_owned))
    };
    for (pkg, fw) in [("next", "next"), ("react", "react"), ("nuxt", "nuxt"), ("vue", "vue"), ("@sveltejs/kit", "sveltekit"), ("svelte", "svelte"), ("solid-js", "solid"), ("astro", "astro")] {
        if dep(pkg).is_some() {
            s.frameworks.push(fw.into());
        }
    }
    if let Some(tw) = dep("tailwindcss") {
        let major = tw.trim_start_matches(|c: char| !c.is_ascii_digit()).chars().next();
        s.styling.push(if major == Some('3') || major == Some('2') { "tailwind-v3" } else { "tailwind-v4" }.into());
    }
    if let Some(scripts) = v.get("scripts").and_then(|x| x.as_object()) {
        for name in ["dev", "start", "serve", "preview", "develop"] {
            if let Some(cmd) = scripts.get(name).and_then(|x| x.as_str()) {
                s.dev_scripts.push((name.into(), cmd.into()));
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Tokens

pub fn kind_of(name: &str, value: &str) -> TokenKind {
    let v = value.trim().to_ascii_lowercase();
    let n = name.to_ascii_lowercase();
    if n.starts_with("shadow") || n.contains("-shadow") {
        return TokenKind::Shadow;
    }
    if n.starts_with("font-") && !n.starts_with("font-size") && !n.starts_with("font-weight") || n.starts_with("font-family") {
        return TokenKind::Font;
    }
    if v.starts_with('#')
        || ["rgb(", "rgba(", "hsl(", "hsla(", "oklch(", "oklab(", "lab(", "lch(", "color(", "color-mix("].iter().any(|p| v.starts_with(p))
        || ["white", "black", "transparent"].contains(&v.as_str())
    {
        return TokenKind::Color;
    }
    // Bare HSL channels (shadcn: `--primary: 222 47% 11%`) are colours too.
    if n.starts_with("color") || hsl_channels(&v) {
        return TokenKind::Color;
    }
    if v.ends_with("px") || v.ends_with("rem") || v.ends_with("em") || v.ends_with('%') || v.ends_with("vw") || v.ends_with("vh") {
        return TokenKind::Dimension;
    }
    if v.parse::<f64>().is_ok() {
        return TokenKind::Number;
    }
    TokenKind::Other
}

fn hsl_channels(v: &str) -> bool {
    let parts: Vec<&str> = v.split_whitespace().collect();
    parts.len() == 3 && parts[0].parse::<f64>().is_ok() && parts[1].ends_with('%') && parts[2].ends_with('%')
}

/// A usable CSS value: shadcn's bare HSL channels become `hsl(…)`.
pub fn css_value(v: &str) -> String {
    let t = v.trim();
    if hsl_channels(t) { format!("hsl({t})") } else { t.to_owned() }
}

fn strip_comments(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(i) = rest.find("/*") {
        out.push_str(&rest[..i]);
        // A comment keeps its line breaks, so line numbers stay true.
        let end = rest[i..].find("*/").map_or(rest.len(), |j| i + j + 2);
        out.extend(rest[i..end].chars().filter(|c| *c == '\n'));
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

/// Custom properties declared for the whole page: `:root`, `html`, `@theme` (light), and `.dark`,
/// `[data-theme=dark]` or a dark `prefers-color-scheme` block (dark).
pub fn css_tokens(css: &str, path: &str) -> Vec<RepoToken> {
    let text = strip_comments(css);
    let mut out = Vec::new();
    let bytes = text.as_bytes();
    // A stack of selectors (prelude text) for the open blocks.
    let mut stack: Vec<String> = Vec::new();
    let mut start = 0usize;
    let mut i = 0usize;
    // Line numbers, counted forward once (declarations come in order).
    let mut lines = Lines { text: &text, at: 0, line: 1 };
    while i < bytes.len() {
        match bytes[i] {
            b'{' => {
                stack.push(text[start..i].trim().to_owned());
                start = i + 1;
            }
            b'}' => {
                decls(&text[start..i], &stack, &mut lines, start, path, &mut out);
                stack.pop();
                start = i + 1;
            }
            b';' => {
                decls(&text[start..=i], &stack, &mut lines, start, path, &mut out);
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    out
}

struct Lines<'a> {
    text: &'a str,
    at: usize,
    line: usize,
}

impl Lines<'_> {
    fn at(&mut self, i: usize) -> usize {
        let i = i.min(self.text.len());
        if i > self.at {
            self.line += self.text.as_bytes()[self.at..i].iter().filter(|b| **b == b'\n').count();
            self.at = i;
        }
        self.line
    }
}

fn decls(chunk: &str, stack: &[String], lines: &mut Lines, at: usize, path: &str, out: &mut Vec<RepoToken>) {
    let d = chunk.trim().trim_end_matches(';').trim();
    let Some(body) = d.strip_prefix("--") else { return };
    let Some((name, value)) = body.split_once(':') else { return };
    let (name, value) = (name.trim(), value.trim().trim_end_matches("!important").trim());
    // `--color-*: initial` is Tailwind's reset of a namespace, not a token.
    if name.is_empty() || value.is_empty() || name.contains(char::is_whitespace) || name.contains('*') || value == "initial" {
        return;
    }
    let mode = scope_mode(stack);
    let Some(dark) = mode else { return };
    let line = lines.at(at + (chunk.len() - chunk.trim_start().len()));
    let source = format!("{path}:{line}");
    let kind = kind_of(name, value);
    out.push(if dark {
        RepoToken { name: name.into(), value: String::new(), dark: Some(value.into()), kind, source }
    } else {
        RepoToken { name: name.into(), value: value.into(), dark: None, kind, source }
    });
}

/// Some(false) for a light/global scope, Some(true) for dark, None for anything else.
fn scope_mode(stack: &[String]) -> Option<bool> {
    let mut dark = false;
    let mut global = false;
    for sel in stack {
        let s = sel.to_ascii_lowercase();
        if s.starts_with("@media") {
            if s.contains("prefers-color-scheme") && s.contains("dark") {
                dark = true;
            } else if !s.contains("prefers-color-scheme") {
                return None;
            }
            continue;
        }
        if s.starts_with("@layer") || s.starts_with("@supports") {
            continue;
        }
        if s.starts_with("@theme") {
            global = true;
            continue;
        }
        let parts: Vec<&str> = s.split(',').map(str::trim).collect();
        let is_dark = |p: &str| p == ".dark" || p.contains(".dark") && p.starts_with(":root") || p.contains("data-theme=\"dark\"") || p.contains("data-theme='dark'") || p.contains("data-theme=dark") || p.contains("data-mode=\"dark\"") || p == "html.dark";
        if parts.iter().any(|p| is_dark(p)) {
            dark = true;
            global = true;
        } else if parts.iter().any(|p| *p == ":root" || *p == "html" || *p == ":host" || p.starts_with(":root[data-theme") || p.starts_with("[data-theme")) {
            global = true;
        } else {
            return None;
        }
    }
    global.then_some(dark)
}

/// Replaces `var(--x)` with x's value where x is known (a few rounds, for chains).
pub fn resolve_vars(tokens: &mut [RepoToken]) {
    let re = var_re();
    for _ in 0..4 {
        let light: BTreeMap<String, String> = tokens.iter().map(|t| (t.name.clone(), t.value.clone())).collect();
        let mut changed = false;
        for t in tokens.iter_mut() {
            for v in [&mut t.value].into_iter().chain(t.dark.as_mut()) {
                if !v.contains("var(") {
                    continue;
                }
                let next = re
                    .replace_all(v, |c: &regex::Captures| {
                        light.get(&c[1]).filter(|x| !x.is_empty()).cloned().unwrap_or_else(|| c[0].to_owned())
                    })
                    .into_owned();
                if next != *v {
                    *v = next;
                    changed = true;
                }
            }
            if t.kind == TokenKind::Other {
                t.kind = kind_of(&t.name, &t.value);
            }
        }
        if !changed {
            break;
        }
    }
}

fn var_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"var\(\s*--([\w-]+)\s*(?:,[^)]*)?\)").unwrap())
}

/// W3C design tokens / Style Dictionary JSON: leaves with `$value` or `value`.
pub fn json_tokens(text: &str, path: &str) -> Vec<RepoToken> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(text) else { return vec![] };
    let mut out = Vec::new();
    fn walk(v: &serde_json::Value, name: &mut Vec<String>, path: &str, out: &mut Vec<RepoToken>) {
        let Some(o) = v.as_object() else { return };
        let leaf = o.get("$value").or_else(|| o.get("value"));
        if let Some(val) = leaf.filter(|x| !x.is_object()) {
            let value = match val {
                serde_json::Value::String(s) => s.clone(),
                other => other.to_string(),
            };
            // `{color.brand}` aliases become var references.
            let value = if value.starts_with('{') && value.ends_with('}') { format!("var(--{})", value[1..value.len() - 1].replace('.', "-")) } else { value };
            let n = name.join("-");
            let ty = o.get("$type").or_else(|| o.get("type")).and_then(|x| x.as_str()).unwrap_or("");
            let kind = match ty {
                "color" => TokenKind::Color,
                "dimension" | "spacing" | "sizing" | "borderRadius" => TokenKind::Dimension,
                "fontFamily" => TokenKind::Font,
                "shadow" | "boxShadow" => TokenKind::Shadow,
                "number" => TokenKind::Number,
                _ => kind_of(&n, &value),
            };
            out.push(RepoToken { name: n, value, dark: None, kind, source: path.to_owned() });
            return;
        }
        for (k, child) in o {
            if k.starts_with('$') {
                continue;
            }
            name.push(k.clone());
            walk(child, name, path, out);
            name.pop();
        }
    }
    walk(&v, &mut Vec::new(), path, &mut out);
    out
}

// A small reader for JavaScript object literals (Tailwind configs, cva variants): strings,
// numbers, identifiers, arrays and objects; anything else (calls, spreads) is skipped.
#[derive(Debug, Clone, PartialEq)]
pub enum Js {
    Str(String),
    Arr(Vec<Js>),
    Obj(Vec<(String, Js)>),
    Other,
}

struct Reader<'a> {
    s: &'a [u8],
    i: usize,
}

impl Reader<'_> {
    fn ws(&mut self) {
        while self.i < self.s.len() {
            let c = self.s[self.i];
            if c.is_ascii_whitespace() {
                self.i += 1;
            } else if c == b'/' && self.s.get(self.i + 1) == Some(&b'/') {
                while self.i < self.s.len() && self.s[self.i] != b'\n' {
                    self.i += 1;
                }
            } else if c == b'/' && self.s.get(self.i + 1) == Some(&b'*') {
                self.i += 2;
                while self.i + 1 < self.s.len() && !(self.s[self.i] == b'*' && self.s[self.i + 1] == b'/') {
                    self.i += 1;
                }
                self.i += 2;
            } else {
                break;
            }
        }
    }

    fn string(&mut self) -> String {
        let q = self.s[self.i];
        self.i += 1;
        let start = self.i;
        while self.i < self.s.len() && self.s[self.i] != q {
            if self.s[self.i] == b'\\' {
                self.i += 1;
            }
            self.i += 1;
        }
        let out = String::from_utf8_lossy(&self.s[start..self.i.min(self.s.len())]).into_owned();
        self.i += 1;
        out
    }

    fn word(&mut self) -> String {
        let start = self.i;
        while self.i < self.s.len() && (self.s[self.i].is_ascii_alphanumeric() || b"_$.-".contains(&self.s[self.i])) {
            self.i += 1;
        }
        String::from_utf8_lossy(&self.s[start..self.i]).into_owned()
    }

    /// Skips one balanced expression up to `,` or a closing bracket at depth 0.
    fn skip(&mut self) {
        let mut depth = 0i32;
        while self.i < self.s.len() {
            let c = self.s[self.i];
            match c {
                b'"' | b'\'' | b'`' => {
                    self.string();
                    continue;
                }
                b'(' | b'[' | b'{' => depth += 1,
                b')' | b']' | b'}' => {
                    if depth == 0 {
                        return;
                    }
                    depth -= 1;
                }
                b',' if depth == 0 => return,
                _ => {}
            }
            self.i += 1;
        }
    }

    fn value(&mut self) -> Js {
        self.ws();
        let Some(&c) = self.s.get(self.i) else { return Js::Other };
        let v = match c {
            b'"' | b'\'' | b'`' => {
                let s = self.string();
                // A template with `${…}` is computed, not a literal.
                if c == b'`' && s.contains("${") { Js::Other } else { Js::Str(s) }
            }
            b'{' => self.object(),
            b'[' => {
                self.i += 1;
                let mut items = Vec::new();
                loop {
                    self.ws();
                    match self.s.get(self.i) {
                        None => break,
                        Some(b']') => {
                            self.i += 1;
                            break;
                        }
                        Some(b',') => self.i += 1,
                        _ => items.push(self.value()),
                    }
                }
                Js::Arr(items)
            }
            c if c.is_ascii_digit() || c == b'-' => Js::Str(self.word()),
            _ => {
                self.skip();
                Js::Other
            }
        };
        // A value followed by more expression (`'a' + b`, a call) is not a literal.
        self.ws();
        if !matches!(self.s.get(self.i), None | Some(b',') | Some(b'}') | Some(b']')) {
            self.skip();
            return Js::Other;
        }
        v
    }

    fn object(&mut self) -> Js {
        self.i += 1;
        let mut fields = Vec::new();
        loop {
            self.ws();
            let Some(&c) = self.s.get(self.i) else { break };
            match c {
                b'}' => {
                    self.i += 1;
                    break;
                }
                b',' => self.i += 1,
                b'.' => {
                    // ...spread
                    self.skip();
                }
                b'"' | b'\'' => {
                    let k = self.string();
                    self.field(k, &mut fields);
                }
                b'[' => {
                    self.skip();
                }
                _ if c.is_ascii_alphanumeric() || c == b'_' || c == b'$' => {
                    let k = self.word();
                    self.field(k, &mut fields);
                }
                _ => self.i += 1,
            }
        }
        Js::Obj(fields)
    }

    fn field(&mut self, k: String, fields: &mut Vec<(String, Js)>) {
        self.ws();
        if self.s.get(self.i) == Some(&b':') {
            self.i += 1;
            fields.push((k, self.value()));
        } else {
            // shorthand `{ a }` or a method: skip it.
            self.skip();
        }
    }
}

/// The object literal that follows `key:` (the first one at or after `from`).
pub fn object_after(src: &str, key: &str, from: usize) -> Option<(Js, usize)> {
    // Plain search (no regex): this runs per file during a scan.
    let b = src.as_bytes();
    let mut at = from;
    while let Some(i) = src.get(at..)?.find(key).map(|i| i + at) {
        at = i + key.len();
        let before_ok = i == 0 || matches!(b[i - 1], b' ' | b'\t' | b'\n' | b'\r' | b',' | b'{');
        if !before_ok {
            continue;
        }
        let mut j = at;
        while j < b.len() && b[j].is_ascii_whitespace() {
            j += 1;
        }
        if b.get(j) != Some(&b':') {
            continue;
        }
        j += 1;
        while j < b.len() && b[j].is_ascii_whitespace() {
            j += 1;
        }
        if b.get(j) != Some(&b'{') {
            continue;
        }
        let mut r = Reader { s: b, i: j };
        let v = r.object();
        return Some((v, r.i));
    }
    None
}

fn get<'a>(o: &'a Js, k: &str) -> Option<&'a Js> {
    match o {
        Js::Obj(f) => f.iter().find(|(n, _)| n == k).map(|(_, v)| v),
        _ => None,
    }
}

/// Tailwind v3 `theme` / `theme.extend` objects, as Tailwind v4 names them.
pub fn tailwind_config_tokens(src: &str, path: &str) -> Vec<RepoToken> {
    let Some((theme, _)) = object_after(src, "theme", 0) else { return vec![] };
    let mut out = Vec::new();
    let groups = [("colors", "color"), ("spacing", "spacing"), ("borderRadius", "radius"), ("fontFamily", "font"), ("boxShadow", "shadow"), ("fontSize", "text")];
    for scope in [Some(&theme), get(&theme, "extend")].into_iter().flatten() {
        for (key, ns) in groups {
            if let Some(obj) = get(scope, key) {
                flatten(obj, ns, path, &mut out);
            }
        }
    }
    out
}

fn flatten(v: &Js, name: &str, path: &str, out: &mut Vec<RepoToken>) {
    match v {
        Js::Str(s) => out.push(RepoToken { name: name.to_owned(), value: s.clone(), dark: None, kind: kind_of(name, s), source: path.to_owned() }),
        Js::Arr(items) => {
            // fontFamily: ['Inter', 'sans-serif']; fontSize: ['14px', {lineHeight}]
            let strs: Vec<String> = items.iter().filter_map(|x| if let Js::Str(s) = x { Some(s.clone()) } else { None }).collect();
            if strs.is_empty() {
                return;
            }
            let value = if name.starts_with("font") {
                strs.iter().map(|s| if s.contains(' ') { format!("\"{s}\"") } else { s.clone() }).collect::<Vec<_>>().join(", ")
            } else {
                strs[0].clone()
            };
            out.push(RepoToken { name: name.to_owned(), kind: kind_of(name, &value), value, dark: None, source: path.to_owned() });
        }
        Js::Obj(fields) => {
            for (k, child) in fields {
                let n = if k == "DEFAULT" { name.to_owned() } else { format!("{name}-{k}") };
                flatten(child, &n, path, out);
            }
        }
        Js::Other => {}
    }
}

// ---------------------------------------------------------------------------------------------
// Components

fn re(cell: &'static OnceLock<Regex>, pat: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pat).unwrap())
}

/// The components a source file exports, with their props.
pub fn components_in(src: &str, path: &str, ext: &str) -> Vec<RepoComponent> {
    let stem = path.rsplit('/').next().unwrap_or(path).split('.').next().unwrap_or("").to_owned();
    match ext {
        "vue" => vec![RepoComponent { name: pascal(&stem), path: path.into(), export: "default".into(), framework: "vue".into(), props: vue_props(src) }],
        "svelte" => vec![RepoComponent { name: pascal(&stem), path: path.into(), export: "default".into(), framework: "svelte".into(), props: svelte_props(src) }],
        _ => react_components(src, path, &stem),
    }
}

fn pascal(s: &str) -> String {
    s.split(['-', '_', ' '])
        .filter(|p| !p.is_empty())
        .map(|p| {
            let mut c = p.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        })
        .collect()
}

fn react_components(src: &str, path: &str, stem: &str) -> Vec<RepoComponent> {
    static FN: OnceLock<Regex> = OnceLock::new();
    static CONST: OnceLock<Regex> = OnceLock::new();
    static DEF: OnceLock<Regex> = OnceLock::new();
    static LIST: OnceLock<Regex> = OnceLock::new();
    static LOCAL: OnceLock<Regex> = OnceLock::new();
    let fn_re = re(&FN, r"export\s+(default\s+)?(?:async\s+)?function\s+([A-Z]\w*)\s*(?:<[^>(]*>)?\s*\(");
    let const_re = re(&CONST, r"export\s+const\s+([A-Z]\w*)\s*(?::[^=]+)?=\s*(?:React\.)?(?:forwardRef|memo)?\s*(?:<[^>]*>)?\s*\(?\s*(?:function\s*\w*\s*)?\(");
    let def_re = re(&DEF, r"export\s+default\s+(?:React\.)?(?:memo\(|forwardRef\()?([A-Z]\w*)\s*\)?\s*;?");
    let list_re = re(&LIST, r"export\s*\{([^}]*)\}");
    let local_re = re(&LOCAL, r"(?:^|\n)\s*(?:const|function)\s+([A-Z]\w*)\s*(?::[^=(]+)?(?:=\s*(?:React\.)?(?:forwardRef|memo)?\s*(?:<[^>]*>)?\s*\(?\s*)?\(");
    let mut out: Vec<RepoComponent> = Vec::new();
    let mut push = |name: &str, export: String, params_at: Option<usize>| {
        if out.iter().any(|c| c.name == name) {
            return;
        }
        let props = props_for(src, name, params_at);
        out.push(RepoComponent { name: name.into(), path: path.into(), export, framework: "react".into(), props });
    };
    for c in fn_re.captures_iter(src) {
        let name = &c[2];
        let export = if c.get(1).is_some() { "default".to_owned() } else { name.to_owned() };
        push(name, export, Some(c.get(0).unwrap().end()));
    }
    for c in const_re.captures_iter(src) {
        push(&c[1], c[1].to_owned(), Some(c.get(0).unwrap().end()));
    }
    let locals: BTreeMap<String, usize> = local_re.captures_iter(src).map(|c| (c[1].to_owned(), c.get(0).unwrap().end())).collect();
    for c in def_re.captures_iter(src) {
        let name = &c[1];
        if let Some(&at) = locals.get(name) {
            push(name, "default".into(), Some(at));
        }
    }
    for c in list_re.captures_iter(src) {
        for item in c[1].split(',') {
            let item = item.trim();
            let (local, exported) = item.split_once(" as ").map_or((item, item), |(a, b)| (a.trim(), b.trim()));
            if exported.starts_with(|ch: char| ch.is_ascii_uppercase())
                && let Some(&at) = locals.get(local)
            {
                push(exported, exported.to_owned(), Some(at));
            }
        }
    }
    // A file's only component named after the file reads better as its name.
    let _ = stem;
    out
}

/// Props of a React component: its `NameProps` (or the annotated, or an inline) type, the
/// destructured parameter's defaults, and the file's cva variants when the component uses them.
fn props_for(src: &str, name: &str, params_at: Option<usize>) -> Vec<RepoProp> {
    let mut props: Vec<RepoProp> = Vec::new();
    let mut ty_name = format!("{name}Props");
    let mut inline: Option<&str> = None;
    let mut defaults: Vec<(String, Option<String>)> = Vec::new();
    // The text naming the props type, to see whether it takes cva's VariantProps.
    let mut ty_text = String::new();
    let annotation = |after: &str| -> Option<usize> {
        let t = after.trim_start();
        t.strip_prefix(':').map(|x| after.len() - x.len())
    };
    if let Some(at) = params_at {
        let rest = &src[at..];
        let rest_t = rest.trim_start();
        let (close, after_at) = if rest_t.starts_with('{') {
            let off = at + (rest.len() - rest_t.len());
            let close = matching(src, off).unwrap_or(off);
            for part in split_top(&src[off + 1..close]) {
                if part.starts_with("...") {
                    continue;
                }
                let (k, d) = part.split_once('=').map_or((part.as_str(), None), |(k, d)| (k.trim(), Some(d.trim().to_owned())));
                let k = k.split(':').next().unwrap_or(k).trim();
                defaults.push((k.to_owned(), d));
            }
            (Some(close), close + 1)
        } else {
            let word: String = rest_t.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
            (None, at + (rest.len() - rest_t.len()) + word.len())
        };
        let _ = close;
        if let Some(colon) = annotation(&src[after_at..]) {
            let t_at = after_at + colon;
            let t = src[t_at..].trim_start();
            let t_at = t_at + (src[t_at..].len() - t.len());
            if t.starts_with('{') {
                if let Some(end) = matching(src, t_at) {
                    inline = Some(&src[t_at + 1..end]);
                }
            } else {
                let n: String = t.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
                if !n.is_empty() {
                    ty_name = n;
                }
            }
        }
    }
    // forwardRef<El, Props>(…): the second type argument.
    if let Some(i) = src.find(&format!("{name} = React.forwardRef<")).or_else(|| src.find(&format!("{name} = forwardRef<"))) {
        let open = src[i..].find('<').map(|o| i + o);
        if let Some(open) = open
            && let Some(close) = matching(src, open)
            && let Some(second) = split_top(&src[open + 1..close]).get(1)
        {
            let n: String = second.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
            if !n.is_empty() {
                ty_name = n;
            }
        }
    }
    let body = inline.or_else(|| type_body(src, &ty_name).map(|(head, body)| {
        ty_text = head.to_owned();
        body
    }));
    if let Some(body) = body {
        props = members(body);
    }
    // cva variants in the file become the options of the props the component takes.
    let uses_variants = ty_text.contains("VariantProps");
    if let Some((Js::Obj(fields), _)) = object_after(src, "variants", 0) {
        for (k, opts) in fields {
            let Js::Obj(o) = opts else { continue };
            let ty = o.iter().map(|(n, _)| format!("'{n}'")).collect::<Vec<_>>().join(" | ");
            let destructured = defaults.iter().any(|(n, _)| *n == k);
            match props.iter_mut().find(|p| p.name == k) {
                Some(p) => p.ty = ty,
                None if uses_variants || destructured => props.push(RepoProp { name: k, ty, optional: true, default: None }),
                None => {}
            }
        }
        if let Some((Js::Obj(d), _)) = object_after(src, "defaultVariants", 0) {
            for (k, v) in d {
                if let (Some(p), Js::Str(s)) = (props.iter_mut().find(|p| p.name == k), v) {
                    p.default = Some(format!("'{s}'"));
                }
            }
        }
    }
    for (k, d) in defaults {
        if matches!(k.as_str(), "className" | "children" | "ref" | "style") && !props.iter().any(|p| p.name == k) {
            continue;
        }
        match props.iter_mut().find(|p| p.name == k) {
            Some(p) => {
                if d.is_some() {
                    p.default = d;
                    p.optional = true;
                }
            }
            None => props.push(RepoProp { name: k, ty: String::new(), optional: d.is_some(), default: d }),
        }
    }
    props
}

/// `interface Name … {body}` or `type Name = … {body}`: the text before the brace and the body.
fn type_body<'a>(src: &'a str, name: &str) -> Option<(&'a str, &'a str)> {
    for kw in ["interface ", "type "] {
        let mut from = 0;
        while let Some(i) = src[from..].find(&format!("{kw}{name}")).map(|i| i + from) {
            from = i + 1;
            let after = &src[i + kw.len() + name.len()..];
            if after.starts_with(|c: char| c.is_alphanumeric() || c == '_') {
                continue;
            }
            let Some(open) = after.find('{').map(|o| i + kw.len() + name.len() + o) else { continue };
            // A `type X = A | B` with no object nearby is not a props shape.
            let head = &src[i..open];
            if head.contains(';') || head.lines().count() > 4 {
                continue;
            }
            let close = matching(src, open)?;
            return Some((head, &src[open + 1..close]));
        }
    }
    None
}

/// The members of a type literal body, comments removed.
fn members(body: &str) -> Vec<RepoProp> {
    let body = strip_comments(body);
    let mut out = Vec::new();
    for part in split_top(&body) {
        let Some((k, t)) = part.split_once(':') else { continue };
        let k = k.trim().trim_start_matches("readonly ").trim();
        if k.is_empty() || k.contains(char::is_whitespace) || k.starts_with('[') || k.contains('(') {
            continue;
        }
        let optional = k.ends_with('?');
        let k = k.trim_end_matches('?').trim_matches(['"', '\'']);
        out.push(RepoProp { name: k.into(), ty: squash(t.trim()), optional, default: None });
    }
    out
}

fn squash(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").trim_end_matches([';', ',']).to_owned()
}

/// The index of the bracket matching the one at `open`.
fn matching(s: &str, open: usize) -> Option<usize> {
    let b = s.as_bytes();
    let (o, c) = match b.get(open)? {
        b'{' => (b'{', b'}'),
        b'(' => (b'(', b')'),
        b'[' => (b'[', b']'),
        b'<' => (b'<', b'>'),
        _ => return None,
    };
    let mut depth = 0;
    let mut i = open;
    while i < b.len() {
        let ch = b[i];
        if ch == b'"' || ch == b'\'' || ch == b'`' {
            i += 1;
            while i < b.len() && b[i] != ch {
                if b[i] == b'\\' {
                    i += 1;
                }
                i += 1;
            }
        } else if ch == o {
            depth += 1;
        } else if ch == c {
            depth -= 1;
            if depth == 0 {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}

/// Splits on `,`, `;` and newlines at bracket depth 0 (type members and parameters).
fn split_top(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut chars = s.chars().peekable();
    while let Some(ch) = chars.next() {
        if let Some(q) = quote {
            cur.push(ch);
            if ch == q {
                quote = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' | '`' => {
                quote = Some(ch);
                cur.push(ch);
            }
            '/' if chars.peek() == Some(&'/') => {
                for c in chars.by_ref() {
                    if c == '\n' {
                        break;
                    }
                }
                if depth == 0 {
                    out.push(std::mem::take(&mut cur));
                }
            }
            '{' | '(' | '[' | '<' => {
                depth += 1;
                cur.push(ch);
            }
            '}' | ')' | ']' | '>' => {
                // `=>` is not a closing bracket.
                if !(ch == '>' && cur.ends_with('=')) {
                    depth -= 1;
                }
                cur.push(ch);
            }
            ',' | ';' | '\n' if depth <= 0 => out.push(std::mem::take(&mut cur)),
            _ => cur.push(ch),
        }
    }
    out.push(cur);
    out.into_iter().map(|p| p.trim().to_owned()).filter(|p| !p.is_empty()).collect()
}

fn vue_props(src: &str) -> Vec<RepoProp> {
    let mut props = Vec::new();
    if let Some(i) = src.find("defineProps<") {
        let open = i + "defineProps".len();
        if let Some(close) = matching(src, open) {
            let inner = src[open + 1..close].trim();
            if inner.starts_with('{') {
                for part in split_top(&inner[1..inner.len().saturating_sub(1)]) {
                    if let Some((k, t)) = part.split_once(':') {
                        let k = k.trim();
                        props.push(RepoProp { name: k.trim_end_matches('?').into(), ty: squash(t), optional: k.ends_with('?'), default: None });
                    }
                }
            }
        }
    } else if let Some((Js::Obj(fields), _)) = object_after(src, "props", 0) {
        for (k, v) in fields {
            let ty = match &v {
                Js::Obj(_) => String::new(),
                _ => String::new(),
            };
            props.push(RepoProp { name: k, ty, optional: true, default: None });
        }
    }
    props
}

fn svelte_props(src: &str) -> Vec<RepoProp> {
    static LET: OnceLock<Regex> = OnceLock::new();
    let let_re = re(&LET, r"export\s+let\s+(\w+)\s*(?::\s*([^=;]+))?(?:=\s*([^;\n]+))?");
    let mut props: Vec<RepoProp> = let_re
        .captures_iter(src)
        .map(|c| RepoProp {
            name: c[1].to_owned(),
            ty: c.get(2).map(|m| squash(m.as_str())).unwrap_or_default(),
            optional: c.get(3).is_some(),
            default: c.get(3).map(|m| m.as_str().trim().to_owned()),
        })
        .collect();
    if let Some(i) = src.find("= $props()") {
        let before = &src[..i];
        if let Some(open) = before.rfind('{')
            && let Some(close) = matching(src, open)
        {
            for part in split_top(&src[open + 1..close]) {
                if part.starts_with("...") {
                    continue;
                }
                let (k, d) = part.split_once('=').map_or((part.as_str(), None), |(k, d)| (k.trim(), Some(d.trim().to_owned())));
                props.push(RepoProp { name: k.trim().into(), ty: String::new(), optional: d.is_some(), default: d });
            }
        }
    }
    props
}

/// Up to `limit` places where `<Name` is used, as `path:line: code`.
pub fn usages(root: &Path, name: &str, limit: usize) -> Vec<String> {
    let (files, _) = walk(root);
    let needle = Regex::new(&format!(r"<{}[\s/>]", regex::escape(name))).unwrap();
    let mut out = Vec::new();
    for f in files {
        let ext = f.extension().and_then(|e| e.to_str()).unwrap_or("");
        if !matches!(ext, "tsx" | "jsx" | "vue" | "svelte" | "astro") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&f) else { continue };
        for (n, line) in text.lines().enumerate() {
            if needle.is_match(line) {
                out.push(format!("{}:{}: {}", rel(root, &f), n + 1, line.trim()));
                if out.len() >= limit {
                    return out;
                }
                break;
            }
        }
    }
    out
}

/// A path inside the repo, refusing anything that escapes it.
/// Where a file may be written in the repo: inside it (through its nearest existing folder, so a
/// link cannot lead out), never under `.git`, dependencies or build output, never a lockfile.
pub fn writable(root: &Path, relative: &str) -> Result<PathBuf, String> {
    let rel = relative.trim().trim_start_matches(['/', '\\']);
    if rel.is_empty() || rel.contains(':') {
        return Err("give a path relative to the repo, e.g. src/components/Hero.tsx".into());
    }
    let parts: Vec<&str> = rel.split(['/', '\\']).filter(|p| !p.is_empty()).collect();
    if parts.iter().any(|p| *p == ".." || *p == ".") {
        return Err("paths must stay inside the linked repo".into());
    }
    if parts.iter().any(|p| matches!(*p, ".git" | "node_modules" | ".next" | "dist" | "build" | ".svelte-kit" | ".turbo" | "target")) {
        return Err(format!("{relative}: Beryl does not write in .git, dependencies or build output"));
    }
    let file = parts.last().copied().unwrap_or_default();
    if matches!(file, "package-lock.json" | "pnpm-lock.yaml" | "yarn.lock" | "bun.lockb" | "bun.lock") || file.starts_with(".env") {
        return Err(format!("{relative}: Beryl does not write lockfiles or environment files"));
    }
    let root_c = root.canonicalize().map_err(|e| e.to_string())?;
    let target = parts.iter().fold(root_c.clone(), |p, s| p.join(s));
    let mut probe = target.clone();
    while !probe.exists() {
        if !probe.pop() {
            return Err("paths must stay inside the linked repo".into());
        }
    }
    let probe_c = probe.canonicalize().map_err(|e| e.to_string())?;
    if !probe_c.starts_with(&root_c) {
        return Err("paths must stay inside the linked repo".into());
    }
    if target.is_dir() {
        return Err(format!("{relative} is a folder"));
    }
    Ok(target)
}

pub fn inside(root: &Path, relative: &str) -> Result<PathBuf, String> {
    let rel = relative.trim_start_matches(['/', '\\']);
    if rel.split(['/', '\\']).any(|p| p == "..") {
        return Err("paths must stay inside the linked repo".into());
    }
    let p = root.join(rel);
    let root_c = root.canonicalize().map_err(|e| e.to_string())?;
    let p_c = p.canonicalize().map_err(|_| format!("{relative} does not exist in the linked repo"))?;
    if !p_c.starts_with(&root_c) {
        return Err("paths must stay inside the linked repo".into());
    }
    Ok(p_c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn css_tokens_light_dark_and_theme() {
        let css = r#"
@import "tailwindcss";
@theme { --color-brand: oklch(0.6 0.2 260); --radius-card: 12px; }
:root { --background: 0 0% 100%; --primary: var(--color-brand); }
.dark { --background: 222 47% 11%; }
.card { --local: 1px; }
@media (min-width: 600px) { :root { --gutter: 24px; } }
"#;
        let mut t = css_tokens(css, "app.css");
        resolve_vars(&mut t);
        let by = |n: &str| t.iter().find(|x| x.name == n).cloned();
        assert_eq!(by("color-brand").unwrap().kind, TokenKind::Color);
        assert_eq!(by("radius-card").unwrap().kind, TokenKind::Dimension);
        assert_eq!(by("primary").unwrap().value, "oklch(0.6 0.2 260)");
        assert!(by("local").is_none() && by("gutter").is_none());
        let dark: Vec<_> = t.iter().filter(|x| x.name == "background").collect();
        assert_eq!(dark.len(), 2);
        assert_eq!(css_value("222 47% 11%"), "hsl(222 47% 11%)");
        assert_eq!(by("color-brand").unwrap().source, "app.css:3");
    }

    #[test]
    fn tailwind_config_and_json_tokens() {
        let cfg = r##"
/** @type {import('tailwindcss').Config} */
module.exports = {
  content: ['./src/**/*.tsx'],
  theme: {
    extend: {
      colors: { brand: { DEFAULT: '#3355ff', 500: "#2244ee" }, ink: 'rgb(10 10 10)' },
      borderRadius: { card: '12px' },
      fontFamily: { sans: ['Inter Variable', 'sans-serif'] },
      spacing: { gutter: `${4 * 6}px` },
    },
  },
  plugins: [require('@tailwindcss/forms')],
}"##;
        let t = tailwind_config_tokens(cfg, "tailwind.config.js");
        let names: Vec<_> = t.iter().map(|x| (x.name.as_str(), x.value.as_str())).collect();
        assert!(names.contains(&("color-brand", "#3355ff")));
        assert!(names.contains(&("color-brand-500", "#2244ee")));
        assert!(names.contains(&("radius-card", "12px")));
        assert!(names.contains(&("font-sans", "\"Inter Variable\", sans-serif")));
        assert!(!names.iter().any(|(n, _)| *n == "spacing-gutter"));
        let json = r##"{"color":{"brand":{"$value":"#ff0000","$type":"color"},"accent":{"$value":"{color.brand}"}},"space":{"sm":{"value":"8px"}}}"##;
        let mut j = json_tokens(json, "tokens.json");
        resolve_vars(&mut j);
        assert!(j.iter().any(|x| x.name == "color-accent" && x.value == "#ff0000"));
        assert!(j.iter().any(|x| x.name == "space-sm" && x.kind == TokenKind::Dimension));
    }

    #[test]
    fn react_components_and_props() {
        let src = r#"
import { cva, type VariantProps } from 'class-variance-authority'
const buttonVariants = cva('inline-flex', {
  variants: {
    variant: { default: 'bg-primary', outline: 'border' },
    size: { sm: 'h-8', lg: 'h-10' },
  },
  defaultVariants: { variant: 'default', size: 'sm' },
})
export interface ButtonProps extends React.ButtonHTMLAttributes<HTMLButtonElement> {
  /** Renders the child. */
  asChild?: boolean
  label: string;
  onPress?: (e: Event) => void
}
export const Button = React.forwardRef<HTMLButtonElement, ButtonProps>(({ className, variant, size, asChild = false, ...props }, ref) => null)
export function Card({ title, padded = true }: { title: string; padded?: boolean }) { return null }
function Hero(props: HeroProps) { return null }
type HeroProps = { heading: string }
export default Hero
const helper = () => 1
"#;
        let cs = components_in(src, "src/ui/button.tsx", "tsx");
        let names: Vec<_> = cs.iter().map(|c| (c.name.as_str(), c.export.as_str())).collect();
        assert_eq!(names, vec![("Card", "Card"), ("Button", "Button"), ("Hero", "default")]);
        let b = &cs[1];
        let p = |n: &str| b.props.iter().find(|x| x.name == n).cloned().unwrap();
        assert_eq!(p("variant").ty, "'default' | 'outline'");
        assert_eq!(p("variant").default.as_deref(), Some("'default'"));
        assert_eq!(p("label").ty, "string");
        assert!(!p("label").optional);
        assert_eq!(p("asChild").default.as_deref(), Some("false"));
        assert_eq!(p("onPress").ty, "(e: Event) => void");
        let card = &cs[0];
        assert!(card.props.iter().any(|x| x.name == "padded" && x.default.as_deref() == Some("true")));
        assert_eq!(cs[2].props[0].name, "heading");
    }

    #[test]
    fn vue_and_svelte_props() {
        let vue = "<script setup lang=\"ts\">\nconst p = defineProps<{ title: string; count?: number }>()\n</script>";
        let c = &components_in(vue, "src/components/stat-card.vue", "vue")[0];
        assert_eq!(c.name, "StatCard");
        assert_eq!(c.props.len(), 2);
        assert!(c.props[1].optional);
        let sv = "<script>\n  export let label: string;\n  export let tone = 'neutral';\n</script>";
        let s = &components_in(sv, "src/lib/Badge.svelte", "svelte")[0];
        assert_eq!(s.props[1].default.as_deref(), Some("'neutral'"));
        let sv5 = "<script>\n let { label, tone = 'info', ...rest } = $props();\n</script>";
        assert_eq!(components_in(sv5, "x/Tag.svelte", "svelte")[0].props.len(), 2);
    }
}
