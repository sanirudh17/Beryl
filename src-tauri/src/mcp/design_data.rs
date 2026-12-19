// SPDX-License-Identifier: AGPL-3.0-only
//! The design database from UI UX Pro Max (nextlevelbuilder/ui-ux-pro-max-skill, MIT), bundled as
//! its CSV files and searched by keyword: styles, palettes, font pairings, product types, landing
//! patterns, charts, UX guidelines, icons, motion, app-interface and UI reasoning rules.
//! `design-system` combines the best match of each into one recommendation, as the skill's
//! `--design-system` does.

use std::sync::OnceLock;

/// Domain name, what it holds, its CSV.
const TABLES: &[(&str, &str, &str)] = &[
    ("product", "Product types", include_str!("guides/ui-ux-pro-max/data/products.csv")),
    ("style", "UI styles", include_str!("guides/ui-ux-pro-max/data/styles.csv")),
    ("color", "Colour palettes", include_str!("guides/ui-ux-pro-max/data/colors.csv")),
    ("typography", "Font pairings", include_str!("guides/ui-ux-pro-max/data/typography.csv")),
    ("landing", "Landing page patterns", include_str!("guides/ui-ux-pro-max/data/landing.csv")),
    ("chart", "Charts", include_str!("guides/ui-ux-pro-max/data/charts.csv")),
    ("ux", "UX guidelines", include_str!("guides/ui-ux-pro-max/data/ux-guidelines.csv")),
    ("icons", "Icons", include_str!("guides/ui-ux-pro-max/data/icons.csv")),
    ("motion", "Motion", include_str!("guides/ui-ux-pro-max/data/motion.csv")),
    ("app", "App interface rules", include_str!("guides/ui-ux-pro-max/data/app-interface.csv")),
    ("reasoning", "UI reasoning rules", include_str!("guides/ui-ux-pro-max/data/ui-reasoning.csv")),
];

/// Domains, for the tool's description and errors.
pub fn domains() -> String {
    let mut d: Vec<&str> = TABLES.iter().map(|t| t.0).collect();
    d.push("design-system");
    d.join(", ")
}

struct Table {
    header: Vec<String>,
    rows: Vec<Vec<String>>,
    /// Each row lower-cased once, for matching.
    hay: Vec<String>,
}

fn tables() -> &'static Vec<Table> {
    static T: OnceLock<Vec<Table>> = OnceLock::new();
    T.get_or_init(|| {
        TABLES
            .iter()
            .map(|(_, _, csv)| {
                let mut all = parse_csv(csv);
                let header = if all.is_empty() { Vec::new() } else { all.remove(0) };
                let rows: Vec<Vec<String>> = all.into_iter().filter(|r| r.iter().any(|c| !c.trim().is_empty())).collect();
                let hay = rows.iter().map(|r| r.join(" ").to_lowercase()).collect();
                Table { header, rows, hay }
            })
            .collect()
    })
}

/// RFC 4180: commas, quoted fields with doubled quotes, line breaks inside quotes.
fn parse_csv(text: &str) -> Vec<Vec<String>> {
    let text = text.trim_start_matches('\u{feff}');
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    field.push('"');
                    chars.next();
                } else {
                    quoted = false;
                }
            } else {
                field.push(c);
            }
            continue;
        }
        match c {
            '"' => quoted = true,
            ',' => row.push(std::mem::take(&mut field)),
            '\r' => {}
            '\n' => {
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
            }
            _ => field.push(c),
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows
}

fn words(q: &str) -> Vec<String> {
    q.to_lowercase()
        .split(|c: char| !c.is_alphanumeric() && c != '-' && c != '#')
        .filter(|w| w.chars().count() >= 2)
        .map(str::to_owned)
        .collect()
}

/// Whether `w` is one of the words of `text`, or the stem of one ("dashboard" in "dashboards"),
/// never a piece of a longer word ("app" is not in "apparel", "home" not in "homepage").
fn has_word(text: &str, w: &str) -> bool {
    let w = w.strip_suffix('s').filter(|s| s.len() >= 3).unwrap_or(w);
    text.split(|c: char| !c.is_alphanumeric() && c != '#')
        .any(|t| t == w || t.strip_suffix('s') == Some(w) || t.strip_suffix("es") == Some(w) || (w.len() >= 5 && t.starts_with(w) && t.len() <= w.len() + 3))
}

/// The best rows of a table for `q`: a word in the first columns (name, keywords) counts most.
fn best(t: &Table, q: &[String], limit: usize) -> Vec<usize> {
    let lead: Vec<String> = t.rows.iter().map(|r| r.iter().take(4).cloned().collect::<Vec<_>>().join(" ").to_lowercase()).collect();
    let mut scored: Vec<(usize, usize)> = t
        .hay
        .iter()
        .enumerate()
        .filter_map(|(i, h)| {
            let s: usize = q.iter().map(|w| if has_word(&lead[i], w) { 3 } else if has_word(h, w) { 1 } else { 0 }).sum();
            (s > 0).then_some((s, i))
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    scored.into_iter().take(limit).map(|(_, i)| i).collect()
}

/// The product type a brief names: scored on the type's own name and keywords only (its style
/// columns say how to design it, not what it is), and none unless two words of the brief agree. A stray word ("dark", "window") no longer hands a brief another product's palette.
fn best_product(t: &Table, q: &[String]) -> Option<usize> {
    let (name, keys) = (t.header.iter().position(|h| h.eq_ignore_ascii_case("Product Type"))?, t.header.iter().position(|h| h.eq_ignore_ascii_case("Keywords"))?);
    // "window" and "windows" are one word of the brief, not two that agree.
    let mut stems: Vec<String> = q.iter().map(|w| w.strip_suffix('s').filter(|s| s.len() >= 3).unwrap_or(w).to_owned()).collect();
    stems.sort();
    stems.dedup();
    let q = &stems;
    let mut top: Option<(usize, usize)> = None;
    for (i, r) in t.rows.iter().enumerate() {
        let (n, k) = (r.get(name).map_or(String::new(), |v| v.to_lowercase()), r.get(keys).map_or(String::new(), |v| v.to_lowercase()));
        let hits: Vec<usize> = q.iter().map(|w| if has_word(&n, w) { 4 } else if has_word(&k, w) { 2 } else { 0 }).filter(|s| *s > 0).collect();
        let s: usize = hits.iter().sum();
        if hits.len() >= 2 && top.is_none_or(|(b, _)| s > b) {
            top = Some((s, i));
        }
    }
    top.map(|(_, i)| i)
}

/// One row as markdown: its name as a heading, then every non-empty column.
fn render(t: &Table, i: usize) -> String {
    let row = &t.rows[i];
    let mut cols = t.header.iter().zip(row.iter()).filter(|(h, v)| !v.trim().is_empty() && !h.eq_ignore_ascii_case("no"));
    let title = cols.next().map(|(_, v)| v.trim().to_owned()).unwrap_or_default();
    let mut out = format!("### {title}\n");
    for (h, v) in cols {
        let v = v.trim().replace('\n', " ");
        let v = if v.chars().count() > 600 { format!("{}…", v.chars().take(600).collect::<String>()) } else { v };
        out.push_str(&format!("- {h}: {v}\n"));
    }
    out
}

fn table(domain: &str) -> Option<(usize, &'static str)> {
    TABLES.iter().position(|t| t.0 == domain).map(|i| (i, TABLES[i].1))
}

/// Searches one domain, or every domain that a design system draws on.
pub fn search(domain: &str, query: &str, limit: usize) -> Result<String, String> {
    let q = words(query);
    if q.is_empty() {
        return Err("pass a query of a few words, e.g. \"fintech dashboard trust\"".into());
    }
    let limit = limit.clamp(1, 10);
    let ts = tables();
    let domain = domain.trim().to_lowercase();
    if domain == "design-system" {
        return Ok(design_system(query, &q));
    }
    let (i, label) = table(&domain).ok_or_else(|| format!("domain is one of {}", domains()))?;
    let hits = best(&ts[i], &q, limit);
    if hits.is_empty() {
        return Ok(format!("No {label} match \"{query}\". Retry once with fewer or other words; otherwise say no verified match was found."));
    }
    let mut out = format!("# {label} for \"{query}\" (UI UX Pro Max)\n\n");
    for h in hits {
        out.push_str(&render(&ts[i], h));
        out.push('\n');
    }
    Ok(out)
}

/// A column of a row by its header name.
fn col<'a>(t: &'a Table, row: usize, name: &str) -> &'a str {
    t.header.iter().position(|h| h.eq_ignore_ascii_case(name)).and_then(|c| t.rows[row].get(c)).map(|v| v.trim()).unwrap_or("")
}

/// The first row whose column `name` contains `needle` (case ignored).
fn find(t: &Table, name: &str, needle: &str) -> Option<usize> {
    let needle = needle.trim().to_lowercase();
    if needle.is_empty() {
        return None;
    }
    let c = t.header.iter().position(|h| h.eq_ignore_ascii_case(name))?;
    t.rows.iter().position(|r| r.get(c).is_some_and(|v| v.to_lowercase().contains(&needle)))
}

/// One coherent recommendation, as the skill's `--design-system`: the product type that fits the
/// query, then the style, palette, landing pattern and reasoning rule that the product's own row
/// names, and font pairings for the reasoning rule's typography mood.
fn design_system(query: &str, q: &[String]) -> String {
    let ts = tables();
    let [product, style, color, typo, landing, reasoning] = ["product", "style", "color", "typography", "landing", "reasoning"].map(|d| &ts[table(d).map_or(0, |t| t.0)]);
    let mut out = format!("# Design system for \"{query}\" (UI UX Pro Max)

Verify each part against the brief; replace any that does not fit.

");
    let Some(p) = best_product(product, q) else {
        out.push_str("No product type in the database fits this brief closely, so no palette or style is suggested from it. Choose the direction from the brief (canvas_guide(\"direction\")), or search one domain: search_design_data(\"style\" or \"color\", \"<mood words>\").
");
        return out;
    };
    let kind = col(product, p, "Product Type").to_owned();
    out.push_str("## Product type

");
    out.push_str(&render(product, p));
    let mut section = |title: &str, t: &Table, rows: Vec<usize>| {
        out.push_str(&format!("
## {title}

"));
        if rows.is_empty() {
            out.push_str("No verified match.
");
        }
        for r in rows {
            out.push_str(&render(t, r));
        }
    };
    let rule = find(reasoning, "UI_Category", &kind).or_else(|| best(reasoning, q, 1).first().copied());
    section("UI reasoning rule", reasoning, rule.into_iter().collect());
    // The styles the product names ("Motion-Driven + Minimalism & Swiss Style", then secondary ones).
    let names = format!("{}+{}", col(product, p, "Primary Style Recommendation"), col(product, p, "Secondary Styles"));
    let mut styles: Vec<usize> = Vec::new();
    for n in names.split(['+', ',']).map(str::trim).filter(|n| n.len() > 2) {
        if let Some(r) = find(style, "Style Category", n).filter(|r| !styles.contains(r)) {
            styles.push(r);
        }
        if styles.len() == 2 {
            break;
        }
    }
    if styles.is_empty() {
        styles = best(style, q, 2);
    }
    section("UI styles", style, styles);
    let palette = find(color, "Product Type", &kind).map(|r| vec![r]).unwrap_or_else(|| best(color, q, 1));
    section("Colour palette", color, palette);
    let mood = rule.map(|r| col(reasoning, r, "Typography_Mood").to_owned()).unwrap_or_default();
    let mut tq = words(&mood);
    tq.extend(q.iter().cloned());
    section("Font pairings", typo, best(typo, &tq, 2));
    // The product names its pattern loosely ("Storytelling-Driven"): its words lead, the query breaks ties.
    let named = col(product, p, "Landing Page Pattern");
    let pattern = find(landing, "Pattern Name", named).map(|r| vec![r]).unwrap_or_else(|| {
        let mut lq = words(&named.replace('-', " "));
        lq.retain(|w| w != "driven" && w != "based");
        let hits = best(landing, &lq, 1);
        if hits.is_empty() { best(landing, q, 1) } else { hits }
    });
    section("Landing page pattern", landing, pattern);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_table_parses_with_its_header() {
        for (t, (name, _, _)) in tables().iter().zip(TABLES) {
            assert!(t.header.len() >= 3, "{name}: header {:?}", t.header);
            assert!(t.rows.len() >= 10, "{name}: {} rows", t.rows.len());
        }
    }

    #[test]
    fn quoted_fields_keep_commas_and_quotes() {
        let r = parse_csv("a,b\n\"x, y\",\"say \"\"hi\"\"\"\n");
        assert_eq!(r, vec![vec!["a", "b"], vec!["x, y", "say \"hi\""]]);
    }

    #[test]
    fn searches_find_styles_and_build_a_system() {
        let s = search("style", "glassmorphism", 3).unwrap();
        assert!(s.to_lowercase().contains("glass"), "{s}");
        let d = search("design-system", "fintech banking dashboard", 1).unwrap();
        for part in ["## Product type", "## UI reasoning rule", "## UI styles", "## Colour palette", "## Font pairings", "## Landing page pattern"] {
            assert!(d.contains(part), "{part} missing");
        }
        // The product row's own links: a portfolio gets its palette and its landing pattern.
        let p = search("design-system", "personal portfolio", 1).unwrap();
        assert!(p.contains("### Portfolio/Personal"), "{p}");
        assert!(!p.contains("Financial Dashboard"), "{p}");
        assert!(p.contains("Storytelling"), "the portfolio's own landing pattern: {p}");
        assert!(search("nope", "x y", 1).is_err());
        // Products that do match still come through.
        assert!(search("design-system", "pomodoro focus timer", 1).unwrap().contains("### Timer & Pomodoro"));
        assert!(search("design-system", "developer tool ide", 1).unwrap().contains("### Developer Tool / IDE"));
    }

    #[test]
    fn words_match_whole_not_inside_others() {
        assert!(has_word("smart home iot", "home") && !has_word("homepage builder", "home"));
        assert!(!has_word("apparel fashion", "app") && has_word("dashboards admin", "dashboard"));
        // A clipboard manager is a tool, not a smart-home dashboard (seen on a real job).
        let d = search("design-system", "redesign screen windows clipboard manager desktop main window quick overlay snippets locked collection settings realistic dark glass mockups plus monochrome logo", 1).unwrap();
        assert!(!d.contains("Smart Home") && !d.contains("Fasting"), "{}", d.lines().take(6).collect::<Vec<_>>().join("\n"));
    }
}
