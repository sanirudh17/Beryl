// SPDX-License-Identifier: AGPL-3.0-only
//! What a source holds (D-200): skills, font families, icon sets, styles (tokens and themes),
//! components with their live demos, and a README excerpt — with the licence found and the exact
//! `install_to_library` / `capture_component` calls to make next. Deterministic: no network here.

use std::collections::BTreeMap;

use serde::Serialize;
use serde_json::json;

use super::fontname::{self, Face};
use super::source::Tree;

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct SkillFound {
    /// The skill's folder in the source ("" for the root).
    pub path: String,
    pub name: String,
    pub description: String,
    pub files: usize,
}

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct FaceFile {
    pub path: String,
    #[serde(flatten)]
    pub face: Face,
}

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct FamilyFound {
    pub family: String,
    pub faces: Vec<FaceFile>,
    pub license: Option<String>,
}

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct IconsFound {
    pub folder: String,
    pub count: usize,
    pub sample: Vec<String>,
}

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ComponentFound {
    pub name: String,
    pub demo: Option<String>,
    pub source_path: Option<String>,
}

#[derive(Debug, Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct Findings {
    pub source: String,
    pub commit: Option<String>,
    pub license: Option<String>,
    pub license_file: Option<String>,
    pub skills: Vec<SkillFound>,
    pub fonts: Vec<FamilyFound>,
    pub icons: Vec<IconsFound>,
    pub styles: Vec<String>,
    pub components: Vec<ComponentFound>,
    pub readme: String,
    /// Best first: skill, font, icons, kit, style, reference.
    pub kinds: Vec<&'static str>,
    pub why: Vec<String>,
    pub warnings: Vec<String>,
    pub next: Vec<String>,
}

/// The licence a text grants, as an SPDX-like id; None when it grants none.
pub fn detect_license(text: &str) -> Option<String> {
    let t = text.to_ascii_lowercase();
    let base = if t.contains("sil open font license") || t.contains("open font license") {
        Some("OFL-1.1")
    } else if t.contains("ubuntu font licen") {
        Some("UFL-1.0")
    } else if t.contains("apache license") && (t.contains("version 2.0") || t.contains("2.0")) {
        Some("Apache-2.0")
    } else if t.contains("gnu affero general public license") {
        Some("AGPL-3.0")
    } else if t.contains("gnu general public license") {
        Some("GPL-3.0")
    } else if t.contains("mozilla public license") {
        Some("MPL-2.0")
    } else if t.contains("mit license") || t.contains("permission is hereby granted, free of charge") {
        Some("MIT")
    } else if t.contains("isc license") || t.contains("permission to use, copy, modify, and/or distribute") {
        Some("ISC")
    } else if t.contains("cc0") || t.contains("creative commons zero") || t.contains("public domain dedication") {
        Some("CC0-1.0")
    } else if t.contains("creative commons attribution 4.0") || t.contains("cc-by-4.0") || t.contains("cc by 4.0") {
        Some("CC-BY-4.0")
    } else if t.contains("redistribution and use in source and binary forms") {
        Some(if t.contains("neither the name") { "BSD-3-Clause" } else { "BSD-2-Clause" })
    } else if t.contains("this is free and unencumbered software released into the public domain") {
        Some("Unlicense")
    } else {
        None
    }?;
    Some(if t.contains("commons clause") { format!("{base} + Commons Clause") } else { base.to_owned() })
}

fn is_license_file(path: &str) -> bool {
    let f = path.rsplit('/').next().unwrap_or(path).to_ascii_lowercase();
    f.starts_with("license") || f.starts_with("licence") || f.starts_with("copying") || f == "ofl.txt" || f.starts_with("ofl")
}

/// The licence nearest to `dir`: its own licence file, else its parents', else the root's
/// (`package.json` "license" counts at each level).
fn license_near(tree: &Tree, dir: &str) -> Option<(String, String)> {
    let mut d = dir.trim_matches('/').to_owned();
    loop {
        let prefix = if d.is_empty() { String::new() } else { format!("{d}/") };
        for (p, b) in &tree.files {
            if let Some(rest) = p.strip_prefix(&prefix) {
                if !rest.contains('/') && is_license_file(rest) {
                    if let Some(l) = detect_license(&String::from_utf8_lossy(b)) {
                        return Some((l, p.clone()));
                    }
                }
            }
        }
        if let Some(pkg) = tree.text(&format!("{prefix}package.json")) {
            if let Some(l) = serde_json::from_str::<serde_json::Value>(&pkg).ok().and_then(|v| v["license"].as_str().map(str::to_owned)).filter(|l| !l.is_empty() && l != "UNLICENSED") {
                return Some((l, format!("{prefix}package.json")));
            }
        }
        if d.is_empty() {
            return None;
        }
        d = d.rsplit_once('/').map(|(a, _)| a.to_owned()).unwrap_or_default();
    }
}

/// `name` and `description` from YAML frontmatter, including folded (`>`, `>-`, `|`) values.
pub fn frontmatter(text: &str) -> Option<(String, String)> {
    let t = text.trim_start_matches('\u{feff}');
    let body = t.strip_prefix("---")?;
    let end = body.find("\n---")?;
    let yaml = &body[..end];
    let mut map: BTreeMap<String, String> = BTreeMap::new();
    let lines: Vec<&str> = yaml.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        if let Some((k, v)) = line.split_once(':').filter(|(k, _)| !k.starts_with(' ') && !k.trim().is_empty()) {
            let v = v.trim();
            if matches!(v, ">" | ">-" | "|" | "|-" | ">+" | "|+") {
                let mut parts = Vec::new();
                while i + 1 < lines.len() && (lines[i + 1].starts_with(' ') || lines[i + 1].trim().is_empty()) {
                    i += 1;
                    parts.push(lines[i].trim());
                }
                map.insert(k.trim().to_owned(), parts.join(" ").trim().to_owned());
            } else {
                map.insert(k.trim().to_owned(), v.trim_matches(['"', '\'']).to_owned());
            }
        }
        i += 1;
    }
    let name = map.get("name").cloned().filter(|n| !n.is_empty())?;
    Some((name, map.get("description").cloned().unwrap_or_default()))
}

const COMPONENT_DIRS: &[&str] = &["components/", "registry/", "src/components/", "src/ui/", "ui/"];

fn component_name(path: &str) -> Option<String> {
    let file = path.rsplit('/').next()?;
    let stem = file.strip_suffix(".tsx").or_else(|| file.strip_suffix(".jsx")).or_else(|| file.strip_suffix(".vue")).or_else(|| file.strip_suffix(".svelte"))?;
    let lower = stem.to_ascii_lowercase();
    if lower == "index" || lower.contains(".test") || lower.contains(".stories") || lower.contains(".spec") || lower.starts_with('_') || lower.contains("demo") || lower.contains("example") {
        return None;
    }
    let inside = COMPONENT_DIRS.iter().any(|d| path.contains(d)) || path.contains("/components/");
    inside.then(|| stem.to_owned())
}

/// Links in a README (markdown) or page (href) that point at component docs or demos.
fn demo_links(text: &str, base: &str) -> Vec<String> {
    let re = regex::Regex::new(r#"(?:href=["']|\]\()([^"')\s#]+)"#).expect("valid regex");
    let origin = base.split('/').take(3).collect::<Vec<_>>().join("/");
    let mut out: Vec<String> = Vec::new();
    for c in re.captures_iter(text) {
        let href = &c[1];
        let url = if href.starts_with("https://") {
            href.to_owned()
        } else if href.starts_with('/') && origin.starts_with("https://") {
            format!("{origin}{href}")
        } else {
            continue;
        };
        let path = url.splitn(4, '/').nth(3).unwrap_or("");
        let looks = path.contains("docs/components/") || path.starts_with("components/") || path.contains("/components/") || path.starts_with("charts/");
        if looks && !path.ends_with("components") && !path.ends_with("components/") && !out.contains(&url) {
            out.push(url);
        }
    }
    out
}

fn readme(tree: &Tree) -> String {
    let key = tree.files.keys().filter(|k| !k.contains('/')).find(|k| k.to_ascii_lowercase().starts_with("readme")).cloned();
    let text = match (key, &tree.page) {
        (Some(k), _) => tree.text(&k).unwrap_or_default(),
        (None, Some(page)) => crate::mcp::assets::page_text(page),
        _ => String::new(),
    };
    let mut s: String = text.chars().take(1500).collect();
    if text.chars().count() > 1500 {
        s.push('…');
    }
    s
}

fn esc(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_default()
}

/// Everything the source holds, and what to call for each part.
pub fn inspect(tree: &Tree) -> Findings {
    let mut f = Findings { source: tree.label.clone(), commit: tree.commit.clone(), readme: readme(tree), ..Findings::default() };
    if let Some((l, p)) = license_near(tree, "") {
        f.license = Some(l);
        f.license_file = Some(p);
    }
    let src = esc(&tree.label);

    // Skills: every SKILL.md, with its folder's other markdown as references.
    for (p, b) in &tree.files {
        let file = p.rsplit('/').next().unwrap_or(p);
        if !file.eq_ignore_ascii_case("skill.md") {
            continue;
        }
        let dir = p.rsplit_once('/').map(|(d, _)| d.to_owned()).unwrap_or_default();
        let (name, description) = frontmatter(&String::from_utf8_lossy(b)).unwrap_or_else(|| (dir.rsplit('/').next().filter(|s| !s.is_empty()).unwrap_or("skill").to_owned(), String::new()));
        let prefix = if dir.is_empty() { String::new() } else { format!("{dir}/") };
        let files = tree.files.keys().filter(|k| k.starts_with(&prefix) && k.ends_with(".md")).count();
        f.skills.push(SkillFound { path: dir, name, description, files });
    }

    // Fonts: group faces by family; keep variable faces when a family has them, and one format.
    let mut fams: BTreeMap<String, Vec<FaceFile>> = BTreeMap::new();
    for (p, b) in &tree.files {
        if let Some(face) = fontname::face(b, p) {
            fams.entry(face.family.clone()).or_default().push(FaceFile { path: p.clone(), face });
        }
    }
    for (family, mut faces) in fams {
        if faces.iter().any(|x| x.face.variable) {
            faces.retain(|x| x.face.variable);
        }
        let best = ["woff2", "ttf", "otf", "woff"].into_iter().find(|fmt| faces.iter().any(|x| x.face.format == *fmt)).unwrap_or("woff2");
        faces.retain(|x| x.face.format == best);
        // One file per weight and style (the shortest path: usually the main build, not a subset).
        faces.sort_by(|a, b| (&a.face.weight, &a.face.style, a.path.len()).cmp(&(&b.face.weight, &b.face.style, b.path.len())));
        faces.dedup_by(|a, b| a.face.weight == b.face.weight && a.face.style == b.face.style);
        let dir = faces.first().and_then(|x| x.path.rsplit_once('/').map(|(d, _)| d.to_owned())).unwrap_or_default();
        let license = license_near(tree, &dir).map(|(l, _)| l);
        f.fonts.push(FamilyFound { family, faces, license });
    }

    // Icon sets: folders of 20+ SVGs and nothing else but metadata.
    let mut svgs: BTreeMap<String, (usize, usize, Vec<String>)> = BTreeMap::new();
    for p in tree.files.keys() {
        let (dir, file) = p.rsplit_once('/').unwrap_or(("", p));
        let e = svgs.entry(dir.to_owned()).or_default();
        let lower = file.to_ascii_lowercase();
        if lower.ends_with(".svg") {
            e.0 += 1;
            if e.2.len() < 8 {
                e.2.push(file.trim_end_matches(".svg").to_owned());
            }
        } else if !(lower.ends_with(".json") || lower.ends_with(".md") || lower.ends_with(".txt") || lower.starts_with('.')) {
            e.1 += 1;
        }
    }
    for (dir, (n, other, sample)) in svgs {
        if n >= 20 && other * 10 < n {
            f.icons.push(IconsFound { folder: dir, count: n, sample });
        }
    }

    // Styles: token files, Tailwind themes, CSS with a run of custom properties at :root.
    for (p, b) in &tree.files {
        let file = p.rsplit('/').next().unwrap_or(p).to_ascii_lowercase();
        let is_tokens = (file.starts_with("tokens") && file.ends_with(".json")) || file.ends_with(".tokens.json") || file.starts_with("tailwind.config.") || file == "theme.json";
        let css_vars = file.ends_with(".css") && {
            let t = String::from_utf8_lossy(b);
            t.find(":root").is_some_and(|i| t[i..].split('}').next().is_some_and(|blk| blk.matches("--").count() >= 8))
        };
        if (is_tokens || css_vars) && !p.contains("node_modules") && !p.contains("test") {
            f.styles.push(p.clone());
        }
    }
    f.styles.truncate(12);

    // Components: their files, and demo pages from the README or the page itself.
    let mut demos = demo_links(&f.readme, &tree.label);
    if let Some(page) = &tree.page {
        for d in demo_links(page, &tree.label) {
            if !demos.contains(&d) {
                demos.push(d);
            }
        }
    }
    let mut seen = std::collections::BTreeSet::new();
    for p in tree.files.keys() {
        if let Some(n) = component_name(p) {
            if seen.insert(n.to_ascii_lowercase()) {
                let key = n.to_ascii_lowercase().replace('_', "-");
                let demo = demos.iter().find(|d| d.trim_end_matches('/').rsplit('/').next().is_some_and(|last| last == key)).cloned();
                f.components.push(ComponentFound { name: n, demo, source_path: Some(p.clone()) });
            }
        }
    }
    for d in &demos {
        let last = d.trim_end_matches('/').rsplit('/').next().unwrap_or(d).to_owned();
        if !f.components.iter().any(|c| c.demo.as_deref() == Some(d)) && !seen.contains(&last) {
            seen.insert(last.clone());
            f.components.push(ComponentFound { name: last, demo: Some(d.clone()), source_path: None });
        }
    }
    f.components.truncate(80);

    // Verdict, warnings and the calls to make.
    let lic = f.license.clone().unwrap_or_else(|| "unknown".into());
    if !f.skills.is_empty() {
        f.kinds.push("skill");
        f.why.push(format!("{} SKILL.md file(s)", f.skills.len()));
        for s in &f.skills {
            f.next.push(format!("install_to_library({})", json!({"kind": "skill", "source": tree.label, "paths": [s.path]})));
        }
    }
    if !f.fonts.is_empty() {
        f.kinds.push("font");
        f.why.push(format!("{} font famil{}", f.fonts.len(), if f.fonts.len() == 1 { "y" } else { "ies" }));
        for fam in &f.fonts {
            match &fam.license {
                Some(l) => f.next.push(format!("install_to_library({})", json!({"kind": "font", "source": tree.label, "name": fam.family, "license": l}))),
                None => f.warnings.push(format!("No licence found for {}. Fonts need an open licence (OFL, Apache, MIT…): ask the user for it, or pick an OFL font with search_design_data('fonts').", fam.family)),
            }
        }
    }
    if !f.icons.is_empty() {
        f.kinds.push("icons");
        f.why.push(format!("{} SVG folder(s)", f.icons.len()));
        for i in &f.icons {
            f.next.push(format!("install_to_library({})", json!({"kind": "icons", "source": tree.label, "paths": [i.folder]})));
        }
    }
    if !f.components.is_empty() {
        f.kinds.push("kit");
        let with_demo = f.components.iter().filter(|c| c.demo.is_some()).count();
        f.why.push(format!("{} component(s), {with_demo} with a live demo", f.components.len()));
        for c in f.components.iter().filter(|c| c.demo.is_some()).take(6) {
            f.next.push(format!("capture_component({}) then look at both images", json!({"url": c.demo})));
        }
        if with_demo == 0 {
            f.next.push("No demo pages found: open the library's docs site with inspect_source({url: '<docs site>'}) to find them, or write each pattern from its source file.".into());
        }
        f.next.push(format!("install_to_library({}) with the captured patterns", json!({"kind": "kit", "source": tree.label, "name": "<library name>", "patterns": "[…]"})));
    }
    if !f.styles.is_empty() {
        f.kinds.push("style");
        f.why.push(format!("token or theme files: {}", f.styles.join(", ")));
        f.next.push(format!("install_to_library({})", json!({"kind": "style", "source": tree.label, "paths": [f.styles[0]]})));
    }
    if f.kinds.is_empty() || !f.readme.is_empty() {
        if f.kinds.is_empty() {
            f.why.push("nothing installable as files: keep what it teaches as a reference".into());
        }
        f.kinds.push("reference");
        f.next.push(format!("install_to_library({}) with your summary of when to use it, then the README excerpt", json!({"kind": "reference", "source": tree.label, "name": "<name>", "text": "<summary + notes>"})));
    }
    if lic.contains("Commons Clause") {
        f.warnings.push("Commons Clause: fine in the user's own library and designs, but never copy its components into a shared kit or file.".into());
    }
    if !tree.skipped.is_empty() {
        f.warnings.push(format!("Left out (too large): {}", tree.skipped.join(", ")));
    }
    let _ = src;
    f
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(files: &[(&str, &[u8])]) -> Tree {
        Tree { label: "https://github.com/acme/kit".into(), files: files.iter().map(|(k, v)| ((*k).to_owned(), v.to_vec())).collect(), ..Tree::default() }
    }
    const MIT: &[u8] = b"MIT License\n\nCopyright (c) 2026 Acme\n\nPermission is hereby granted, free of charge, to any person";
    const OFL: &[u8] = b"Copyright 2020 The Inter Project Authors\n\nThis Font Software is licensed under the SIL Open Font License, Version 1.1.";

    #[test]
    fn a_skills_collection_gives_each_skill() {
        let t = tree(&[
            ("LICENSE", MIT),
            ("skills/a/SKILL.md", b"---\nname: alpha\ndescription: >\n  Make charts look\n  intentional.\n---\n# A"),
            ("skills/a/rules/taste.md", b"# taste"),
            ("skills/b/SKILL.md", b"---\nname: \"beta\"\ndescription: Beta things\n---\n"),
        ]);
        let f = inspect(&t);
        assert_eq!(f.skills.len(), 2);
        assert_eq!((f.skills[0].name.as_str(), f.skills[0].description.as_str(), f.skills[0].files), ("alpha", "Make charts look intentional.", 2));
        assert_eq!(f.kinds[0], "skill");
        assert_eq!(f.license.as_deref(), Some("MIT"));
        assert!(f.next[0].contains(r#""kind":"skill""#) && f.next[0].contains("skills/a"), "{}", f.next[0]);
    }

    #[test]
    fn a_font_repo_gives_one_family_with_its_licence() {
        let reg = fontname::test_ttf("Inter", "Regular", 400, false);
        let bold = fontname::test_ttf("Inter", "Bold", 700, false);
        let t = tree(&[("OFL.txt", OFL), ("fonts/ttf/Inter-Regular.ttf", &reg), ("fonts/ttf/Inter-Bold.ttf", &bold), ("docs/x.md", b"# x")]);
        let f = inspect(&t);
        assert_eq!(f.fonts.len(), 1);
        let fam = &f.fonts[0];
        assert_eq!(fam.family, "Inter");
        assert_eq!(fam.faces.iter().map(|x| x.face.weight.as_str()).collect::<Vec<_>>(), ["400", "700"]);
        assert_eq!(fam.license.as_deref(), Some("OFL-1.1"));
        assert!(f.next.iter().any(|n| n.contains(r#""kind":"font""#) && n.contains("OFL-1.1")));
    }

    #[test]
    fn woff2_wins_and_variable_faces_replace_statics() {
        let t = tree(&[
            ("OFL.txt", OFL),
            ("fonts/Geist-Regular.ttf", b"x"),
            ("fonts/Geist-Regular.woff2", b"x"),
            ("fonts/Geist-Bold.woff2", b"x"),
            ("fonts/variable/Geist[wght].woff2", b"x"),
        ]);
        let fam = &inspect(&t).fonts[0];
        assert_eq!(fam.faces.len(), 1);
        assert!(fam.faces[0].face.variable && fam.faces[0].path.ends_with("Geist[wght].woff2"));
    }

    #[test]
    fn unlicensed_fonts_are_flagged_not_offered() {
        let t = tree(&[("Brand-Regular.woff2", b"x"), ("README.md", b"All rights reserved.")]);
        let f = inspect(&t);
        assert!(f.warnings.iter().any(|w| w.contains("No licence found for Brand")));
        assert!(!f.next.iter().any(|n| n.contains(r#""kind":"font""#)));
    }

    #[test]
    fn svg_folders_are_icon_sets() {
        let names: Vec<String> = (0..25).map(|i| format!("icons/i{i:02}.svg")).collect();
        let mut files: Vec<(&str, &[u8])> = names.iter().map(|n| (n.as_str(), b"<svg/>".as_slice())).collect();
        files.push(("LICENSE", MIT));
        files.push(("assets/logo.svg", b"<svg/>"));
        let f = inspect(&tree(&files));
        assert_eq!(f.icons.len(), 1);
        assert_eq!((f.icons[0].folder.as_str(), f.icons[0].count), ("icons", 25));
    }

    #[test]
    fn tokens_are_styles_and_components_find_their_demos() {
        let t = Tree {
            label: "https://bklit.com".into(),
            page: Some(r#"<a href="/docs/components/area-chart">Area</a> <a href="/docs/components">All</a> <a href="https://x.com/y">x</a>"#.into()),
            files: [("index.html".to_owned(), b"<html></html>".to_vec())].into_iter().collect(),
            ..Tree::default()
        };
        let f = inspect(&t);
        assert_eq!(f.components.len(), 1);
        assert_eq!(f.components[0].demo.as_deref(), Some("https://bklit.com/docs/components/area-chart"));
        assert!(f.next.iter().any(|n| n.starts_with("capture_component(")));
        let t = tree(&[("tokens.json", br##"{"color":{"bg":{"$value":"#000"}}}"##), ("src/components/ui/button.tsx", b"export"), ("src/components/ui/button.test.tsx", b"")]);
        let f = inspect(&t);
        assert_eq!(f.styles, ["tokens.json"]);
        assert_eq!(f.components.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["button"]);
    }

    #[test]
    fn licences_are_recognised() {
        assert_eq!(detect_license(std::str::from_utf8(MIT).unwrap()).as_deref(), Some("MIT"));
        assert_eq!(detect_license(std::str::from_utf8(OFL).unwrap()).as_deref(), Some("OFL-1.1"));
        assert_eq!(detect_license("Apache License\nVersion 2.0, January 2004").as_deref(), Some("Apache-2.0"));
        assert_eq!(detect_license("MIT License … Commons Clause License Condition v1.0").as_deref(), Some("MIT + Commons Clause"));
        assert_eq!(detect_license("Copyright 2026. All rights reserved."), None);
    }

    #[test]
    fn a_plain_page_becomes_a_reference() {
        let t = Tree { label: "https://tidydesign.co".into(), page: Some("<title>Tidy</title><p>A design canvas.</p>".into()), files: [("index.html".to_owned(), b"x".to_vec())].into_iter().collect(), ..Tree::default() };
        let f = inspect(&t);
        assert_eq!(f.kinds, ["reference"]);
        assert!(f.readme.contains("A design canvas"), "{}", f.readme);
    }
}
