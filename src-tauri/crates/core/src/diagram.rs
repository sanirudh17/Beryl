// SPDX-License-Identifier: AGPL-3.0-only
//! Mermaid to editable diagrams (step 11, D-164): flowcharts, sequence, state and journey
//! diagrams are parsed and laid out here, then written as ordinary layers in one frame. Each
//! box is a layer with its text, each connector an SVG layer named after its ends, so everything
//! can be moved, restyled and edited like the rest of the canvas. No Mermaid runtime is shipped.

use crate::html::{escape_attr, escape_text};
use std::collections::{HashMap, HashSet};

const INK: &str = "#1d1d1f";
const LINE: &str = "#55575d";
const FILL: &str = "#ffffff";
const SOFT: &str = "#f2f3f5";
const FONT: &str = "font-family: Geist, system-ui, sans-serif";

#[derive(Debug, Clone, Copy, PartialEq)]
enum Shape {
    Rect,
    Round,
    Stadium,
    Diamond,
    Circle,
    Start,
    End,
}

#[derive(Debug, Clone)]
struct Node {
    id: String,
    label: String,
    shape: Shape,
}

#[derive(Debug, Clone)]
struct Edge {
    from: String,
    to: String,
    label: String,
    dashed: bool,
    thick: bool,
    arrow: bool,
}

/// A laid-out diagram: the frame's size and its content.
#[derive(Debug, Clone)]
pub struct Built {
    pub kind: &'static str,
    pub html: String,
    pub w: f64,
    pub h: f64,
    pub boxes: usize,
    pub connectors: usize,
}

/// Parses Mermaid source and lays it out.
pub fn build(src: &str) -> Result<Built, String> {
    let lines: Vec<&str> = src
        .lines()
        .map(|l| l.split("%%").next().unwrap_or("").trim())
        .filter(|l| !l.is_empty())
        .collect();
    let first_line = *lines.first().ok_or("the diagram is empty")?;
    // `graph LR; A-->B` puts statements on the header line.
    let (head, inline) = first_line.split_once(';').unwrap_or((first_line, ""));
    let first = head.split_whitespace().next().unwrap_or("").to_ascii_lowercase();
    let mut body: Vec<&str> = inline.split(';').map(str::trim).filter(|l| !l.is_empty()).collect();
    body.extend_from_slice(&lines[1..]);
    let body = &body[..];
    if lines.len() > 600 {
        return Err("diagrams hold up to 600 lines".into());
    }
    match first.as_str() {
        "flowchart" | "graph" => {
            let dir = head.split_whitespace().nth(1).unwrap_or("TD").to_ascii_uppercase();
            let (nodes, edges) = flowchart(body)?;
            Ok(layered("flowchart", &nodes, &edges, dir == "LR" || dir == "RL"))
        }
        "statediagram" | "statediagram-v2" => {
            let (nodes, edges) = state(body)?;
            let lr = body.iter().any(|l| l.eq_ignore_ascii_case("direction LR"));
            Ok(layered("state", &nodes, &edges, lr))
        }
        "sequencediagram" => sequence(body),
        "journey" => journey(body),
        _ => Err(format!("{first:?} is not a diagram Beryl draws (flowchart, sequenceDiagram, stateDiagram, journey)")),
    }
}

// ---------- parsing ----------

fn clean(s: &str) -> String {
    s.trim().trim_matches('"').replace("<br>", " ").replace("<br/>", " ").trim().to_owned()
}

/// `A[label]`, `A(label)`, `A([label])`, `A{label}`, `A((label))`, `A>label]` or a bare id.
fn node_ref(s: &str) -> Option<Node> {
    let s = s.trim().trim_end_matches(';').trim();
    if s.is_empty() {
        return None;
    }
    let cut = s.find(['[', '(', '{', '>']).unwrap_or(s.len());
    let id = s[..cut].trim();
    if id.is_empty() || !id.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-' || c == '.') {
        return None;
    }
    let rest = &s[cut..];
    let (shape, label) = if let Some(x) = rest.strip_prefix("((").and_then(|r| r.strip_suffix("))")) {
        (Shape::Circle, x)
    } else if let Some(x) = rest.strip_prefix("([").and_then(|r| r.strip_suffix("])")) {
        (Shape::Stadium, x)
    } else if let Some(x) = rest.strip_prefix('[').and_then(|r| r.strip_suffix(']')) {
        (Shape::Rect, x.trim_start_matches(['/', '\\']).trim_end_matches(['/', '\\']))
    } else if let Some(x) = rest.strip_prefix('(').and_then(|r| r.strip_suffix(')')) {
        (Shape::Round, x)
    } else if let Some(x) = rest.strip_prefix('{').and_then(|r| r.strip_suffix('}')) {
        (Shape::Diamond, x.trim_start_matches('{').trim_end_matches('}'))
    } else if let Some(x) = rest.strip_prefix('>').and_then(|r| r.strip_suffix(']')) {
        (Shape::Rect, x)
    } else if rest.is_empty() {
        (Shape::Rect, id)
    } else {
        return None;
    };
    Some(Node { id: id.to_owned(), label: clean(label), shape })
}

const LINKS: &[(&str, bool, bool, bool)] = &[
    // (token, dashed, thick, arrow), longest first
    ("-.->", true, false, true),
    ("==>", false, true, true),
    ("-->", false, false, true),
    ("-.-", true, false, false),
    ("===", false, true, false),
    ("---", false, false, false),
];

/// Where a link starts, its length, dashed, thick, arrow, and an inline label.
type Link = (usize, usize, bool, bool, bool, String);

fn find_link(s: &str) -> Option<Link> {
    // `A -- text --> B` and `A -. text .-> B` carry a label inside the link.
    let mut best: Option<Link> = None;
    for (tok, dashed, thick, arrow) in LINKS {
        if let Some(i) = s.find(tok)
            && best.as_ref().is_none_or(|b| i < b.0)
        {
            best = Some((i, tok.len(), *dashed, *thick, *arrow, String::new()));
        }
    }
    for (open, close, dashed, thick) in [("-- ", "-->", false, false), ("-. ", ".->", true, false), ("== ", "==>", false, true)] {
        if let Some(i) = s.find(open)
            && let Some(j) = s[i + open.len()..].find(close)
            && best.as_ref().is_none_or(|b| i <= b.0)
        {
            let label = s[i + open.len()..i + open.len() + j].trim().to_owned();
            best = Some((i, open.len() + j + close.len(), dashed, thick, true, label));
        }
    }
    best
}

fn flowchart(body: &[&str]) -> Result<(Vec<Node>, Vec<Edge>), String> {
    let mut nodes: Vec<Node> = Vec::new();
    let mut edges = Vec::new();
    let add = |n: Node, nodes: &mut Vec<Node>| {
        if let Some(x) = nodes.iter_mut().find(|x| x.id == n.id) {
            if n.label != n.id || x.label == x.id {
                x.label = n.label;
                x.shape = n.shape;
            }
        } else {
            nodes.push(n);
        }
    };
    for raw in body {
        let low = raw.to_ascii_lowercase();
        if ["subgraph", "end", "classdef", "class ", "style ", "linkstyle", "click ", "direction"].iter().any(|k| low.starts_with(k)) {
            continue;
        }
        for stmt in raw.split(';') {
            let mut rest = stmt.trim();
            let mut prev: Option<Vec<String>> = None;
            let mut pending: Option<(bool, bool, bool, String)> = None;
            loop {
                let (part, next) = match find_link(rest) {
                    Some((i, len, d, t, a, label)) => {
                        let part = &rest[..i];
                        let mut after = &rest[i + len..];
                        let mut label = label;
                        if let Some(r) = after.trim_start().strip_prefix('|')
                            && let Some(j) = r.find('|')
                        {
                            label = r[..j].trim().to_owned();
                            after = &r[j + 1..];
                        }
                        (part, Some((d, t, a, label, after)))
                    }
                    None => (rest, None),
                };
                let ids: Vec<String> = part
                    .split('&')
                    .filter_map(|p| {
                        let n = node_ref(p)?;
                        let id = n.id.clone();
                        add(n, &mut nodes);
                        Some(id)
                    })
                    .collect();
                if ids.is_empty() && !part.trim().is_empty() {
                    return Err(format!("could not read {:?}", part.trim()));
                }
                if let (Some(from), Some((d, t, a, label))) = (&prev, pending.take()) {
                    for f in from {
                        for to in &ids {
                            edges.push(Edge { from: f.clone(), to: to.clone(), label: clean(&label), dashed: d, thick: t, arrow: a });
                        }
                    }
                }
                match next {
                    Some((d, t, a, label, after)) => {
                        prev = Some(ids);
                        pending = Some((d, t, a, label));
                        rest = after;
                    }
                    None => break,
                }
            }
        }
    }
    if nodes.is_empty() {
        return Err("the flowchart has no nodes".into());
    }
    Ok((nodes, edges))
}

fn state(body: &[&str]) -> Result<(Vec<Node>, Vec<Edge>), String> {
    let mut nodes: Vec<Node> = Vec::new();
    let mut edges = Vec::new();
    let mut names: HashMap<String, String> = HashMap::new();
    let mut ends = 0;
    let node = |raw: &str, is_target: bool, nodes: &mut Vec<Node>, ends: &mut usize| -> String {
        let raw = raw.trim();
        if raw == "[*]" {
            let (id, shape) = if is_target {
                *ends += 1;
                (format!("end{}", *ends), Shape::End)
            } else {
                ("start".to_owned(), Shape::Start)
            };
            if !nodes.iter().any(|n| n.id == id) {
                nodes.push(Node { id: id.clone(), label: String::new(), shape });
            }
            return id;
        }
        let id = raw.to_owned();
        if !nodes.iter().any(|n| n.id == id) {
            nodes.push(Node { id: id.clone(), label: id.clone(), shape: Shape::Round });
        }
        id
    };
    for l in body {
        let low = l.to_ascii_lowercase();
        if low.starts_with("direction") || low.starts_with("note") || *l == "}" || low.starts_with("classdef") {
            continue;
        }
        if let Some(r) = l.strip_prefix("state ") {
            // state "Long name" as A
            if let Some((name, id)) = r.split_once(" as ") {
                names.insert(id.trim().trim_end_matches('{').trim().to_owned(), clean(name));
            }
            continue;
        }
        if let Some((a, rest)) = l.split_once("-->") {
            let (b, label) = rest.split_once(':').map_or((rest, ""), |(b, t)| (b, t));
            let from = node(a, false, &mut nodes, &mut ends);
            let to = node(b, true, &mut nodes, &mut ends);
            edges.push(Edge { from, to, label: clean(label), dashed: false, thick: false, arrow: true });
        } else if let Some((id, desc)) = l.split_once(':') {
            let id = node(id, false, &mut nodes, &mut ends);
            names.insert(id, clean(desc));
        } else if !l.contains(' ') {
            node(l, false, &mut nodes, &mut ends);
        }
    }
    for n in &mut nodes {
        if let Some(name) = names.get(&n.id) {
            n.label = name.clone();
        }
    }
    if nodes.is_empty() {
        return Err("the state diagram has no states".into());
    }
    Ok((nodes, edges))
}

// ---------- drawing ----------

fn text_w(s: &str, px: f64) -> f64 {
    s.chars().map(|c| if c.is_uppercase() { 0.66 } else if c == ' ' { 0.3 } else { 0.55 }).sum::<f64>() * px
}

fn size(n: &Node) -> (f64, f64) {
    match n.shape {
        Shape::Start | Shape::End => (22.0, 22.0),
        Shape::Circle => {
            let d = (text_w(&n.label, 14.0) + 32.0).max(72.0);
            (d, d)
        }
        Shape::Diamond => ((text_w(&n.label, 14.0) * 1.5 + 48.0).max(120.0), 84.0),
        _ => ((text_w(&n.label, 14.0) + 40.0).clamp(112.0, 280.0), 52.0),
    }
}

fn box_html(n: &Node, x: f64, y: f64, w: f64, h: f64) -> String {
    let base = format!("position: absolute; left: {x:.0}px; top: {y:.0}px; width: {w:.0}px; height: {h:.0}px; box-sizing: border-box");
    let name = escape_attr(if n.label.is_empty() { &n.id } else { &n.label });
    match n.shape {
        Shape::Start => format!("<div data-b-name=\"Start\" style=\"{base}; border-radius: 50%; background: {INK}\"></div>"),
        Shape::End => format!("<div data-b-name=\"End\" style=\"{base}; border-radius: 50%; border: 2px solid {INK}; background: {FILL}; box-shadow: inset 0 0 0 3px {FILL}, inset 0 0 0 9px {INK}\"></div>"),
        Shape::Diamond => format!(
            "<div data-b-name=\"{name}\" style=\"{base}\"><svg data-b-name=\"Diamond\" width=\"{w:.0}\" height=\"{h:.0}\" viewBox=\"0 0 {w:.0} {h:.0}\" style=\"position: absolute; left: 0px; top: 0px\"><path d=\"M{:.1} 1 L{:.1} {:.1} L{:.1} {:.1} L1 {:.1} Z\" fill=\"{FILL}\" stroke=\"{INK}\" stroke-width=\"1.5\"/></svg><p style=\"position: absolute; inset: 0px; margin: 0px; display: flex; align-items: center; justify-content: center; text-align: center; padding: 0px 28px; font-size: 13px; line-height: 1.25; color: {INK}; {FONT}\">{}</p></div>",
            w / 2.0, w - 1.0, h / 2.0, w / 2.0, h - 1.0, h / 2.0, escape_text(&n.label)
        ),
        _ => {
            let radius = match n.shape {
                Shape::Round => "12px",
                Shape::Stadium | Shape::Circle => "999px",
                _ => "4px",
            };
            format!(
                "<p data-b-name=\"{name}\" style=\"{base}; margin: 0px; display: flex; align-items: center; justify-content: center; text-align: center; padding: 6px 14px; border: 1.5px solid {INK}; border-radius: {radius}; background: {FILL}; color: {INK}; font-size: 14px; line-height: 1.25; font-weight: 500; {FONT}\">{}</p>",
                escape_text(&n.label)
            )
        }
    }
}

/// An SVG connector through `pts`, with an arrowhead at the end, as its own layer.
fn connector(name: &str, pts: &[(f64, f64)], dashed: bool, thick: bool, arrow: bool) -> String {
    let (minx, miny) = pts.iter().fold((f64::MAX, f64::MAX), |a, p| (a.0.min(p.0), a.1.min(p.1)));
    let (maxx, maxy) = pts.iter().fold((f64::MIN, f64::MIN), |a, p| (a.0.max(p.0), a.1.max(p.1)));
    let pad = 8.0;
    let (ox, oy) = (minx - pad, miny - pad);
    let (w, h) = (maxx - minx + pad * 2.0, maxy - miny + pad * 2.0);
    let d: String = pts.iter().enumerate().map(|(i, p)| format!("{}{:.1} {:.1}", if i == 0 { "M" } else { " L" }, p.0 - ox, p.1 - oy)).collect();
    let sw = if thick { 2.5 } else { 1.5 };
    let dash = if dashed { " stroke-dasharray=\"5 4\"" } else { "" };
    let mut head = String::new();
    if arrow && pts.len() >= 2 {
        let (a, b) = (pts[pts.len() - 2], pts[pts.len() - 1]);
        let ang = (b.1 - a.1).atan2(b.0 - a.0);
        let (l, wd) = (9.0, 4.5);
        let bx = b.0 - ox;
        let by = b.1 - oy;
        let p1 = (bx - l * ang.cos() + wd * ang.sin(), by - l * ang.sin() - wd * ang.cos());
        let p2 = (bx - l * ang.cos() - wd * ang.sin(), by - l * ang.sin() + wd * ang.cos());
        head = format!("<path d=\"M{bx:.1} {by:.1} L{:.1} {:.1} L{:.1} {:.1} Z\" fill=\"{LINE}\"/>", p1.0, p1.1, p2.0, p2.1);
    }
    format!(
        "<svg data-b-name=\"{}\" width=\"{w:.0}\" height=\"{h:.0}\" viewBox=\"0 0 {w:.0} {h:.0}\" style=\"position: absolute; left: {ox:.0}px; top: {oy:.0}px; overflow: visible\"><path d=\"{d}\" fill=\"none\" stroke=\"{LINE}\" stroke-width=\"{sw}\"{dash}/>{head}</svg>",
        escape_attr(name)
    )
}

fn label_html(text: &str, cx: f64, cy: f64) -> String {
    let w = text_w(text, 12.0) + 14.0;
    format!(
        "<p data-b-name=\"Label · {}\" style=\"position: absolute; left: {:.0}px; top: {:.0}px; width: {w:.0}px; margin: 0px; padding: 2px 7px; box-sizing: border-box; text-align: center; border-radius: 4px; background: {SOFT}; color: {INK}; font-size: 12px; line-height: 16px; {FONT}\">{}</p>",
        escape_attr(text),
        cx - w / 2.0,
        cy - 10.0,
        escape_text(text)
    )
}

/// Layered layout (Sugiyama, lightly): ranks by longest path with back edges set aside, order
/// in a rank by the barycentre of neighbours, then elbow connectors between rank gaps.
fn layered(kind: &'static str, nodes: &[Node], edges: &[Edge], lr: bool) -> Built {
    let idx: HashMap<&str, usize> = nodes.iter().enumerate().map(|(i, n)| (n.id.as_str(), i)).collect();
    let n = nodes.len();
    // Back edges (cycles) by DFS order.
    let mut out: Vec<Vec<usize>> = vec![Vec::new(); n];
    for e in edges {
        if let (Some(&a), Some(&b)) = (idx.get(e.from.as_str()), idx.get(e.to.as_str())) {
            out[a].push(b);
        }
    }
    let mut state = vec![0u8; n];
    let mut back: HashSet<(usize, usize)> = HashSet::new();
    fn dfs(v: usize, out: &[Vec<usize>], state: &mut [u8], back: &mut HashSet<(usize, usize)>) {
        state[v] = 1;
        for &w in &out[v] {
            if state[w] == 1 {
                back.insert((v, w));
            } else if state[w] == 0 {
                dfs(w, out, state, back);
            }
        }
        state[v] = 2;
    }
    for v in 0..n {
        if state[v] == 0 {
            dfs(v, &out, &mut state, &mut back);
        }
    }
    let mut rank = vec![0usize; n];
    for _ in 0..n {
        let mut moved = false;
        for (a, list) in out.iter().enumerate() {
            for &b in list {
                if a != b && !back.contains(&(a, b)) && rank[b] < rank[a] + 1 {
                    rank[b] = rank[a] + 1;
                    moved = true;
                }
            }
        }
        if !moved {
            break;
        }
    }
    let ranks = rank.iter().copied().max().unwrap_or(0) + 1;
    let mut layers: Vec<Vec<usize>> = vec![Vec::new(); ranks];
    for v in 0..n {
        layers[rank[v]].push(v);
    }
    let mut pos = vec![0.0f64; n];
    for layer in &layers {
        for (i, &v) in layer.iter().enumerate() {
            pos[v] = i as f64;
        }
    }
    for sweep in 0..4 {
        let order: Vec<usize> = if sweep % 2 == 0 { (1..ranks).collect() } else { (0..ranks.saturating_sub(1)).rev().collect() };
        for r in order {
            let mut keyed: Vec<(f64, usize)> = layers[r]
                .iter()
                .map(|&v| {
                    let nb: Vec<f64> = edges
                        .iter()
                        .filter_map(|e| {
                            let (a, b) = (*idx.get(e.from.as_str())?, *idx.get(e.to.as_str())?);
                            let other = if b == v { a } else if a == v { b } else { return None };
                            let want = if sweep % 2 == 0 { r.checked_sub(1) } else { Some(r + 1) };
                            (Some(rank[other]) == want).then_some(pos[other])
                        })
                        .collect();
                    (if nb.is_empty() { pos[v] } else { nb.iter().sum::<f64>() / nb.len() as f64 }, v)
                })
                .collect();
            keyed.sort_by(|a, b| a.0.total_cmp(&b.0));
            layers[r] = keyed.iter().map(|k| k.1).collect();
            for (i, &v) in layers[r].iter().enumerate() {
                pos[v] = i as f64;
            }
        }
    }
    // Sizes and coordinates: main axis = ranks, cross axis = order in a rank.
    let sizes: Vec<(f64, f64)> = nodes.iter().map(size).collect();
    let (gap_main, gap_cross, margin) = (if lr { 96.0 } else { 72.0 }, 48.0, 48.0);
    let main_of = |s: (f64, f64)| if lr { s.0 } else { s.1 };
    let cross_of = |s: (f64, f64)| if lr { s.1 } else { s.0 };
    let rank_main: Vec<f64> = layers.iter().map(|l| l.iter().map(|&v| main_of(sizes[v])).fold(0.0, f64::max)).collect();
    let rank_cross: Vec<f64> = layers.iter().map(|l| l.iter().map(|&v| cross_of(sizes[v])).sum::<f64>() + gap_cross * (l.len().saturating_sub(1)) as f64).collect();
    let widest = rank_cross.iter().copied().fold(0.0, f64::max);
    let mut center = vec![(0.0, 0.0); n];
    let mut m = margin;
    for (r, layer) in layers.iter().enumerate() {
        let mut c = margin + (widest - rank_cross[r]) / 2.0;
        for &v in layer {
            let cs = cross_of(sizes[v]);
            let (mc, cc) = (m + rank_main[r] / 2.0, c + cs / 2.0);
            center[v] = if lr { (mc, cc) } else { (cc, mc) };
            c += cs + gap_cross;
        }
        m += rank_main[r] + gap_main;
    }
    let total_main = m - gap_main + margin;
    let total_cross = widest + margin * 2.0;
    let (w, h) = if lr { (total_main, total_cross) } else { (total_cross, total_main) };

    let mut html = String::new();
    let mut connectors = 0;
    for e in edges {
        let (Some(&a), Some(&b)) = (idx.get(e.from.as_str()), idx.get(e.to.as_str())) else { continue };
        let (ca, cb) = (center[a], center[b]);
        let (sa, sb) = (sizes[a], sizes[b]);
        let pts: Vec<(f64, f64)> = if a == b {
            // A loop on the node's far side.
            let (x, y) = (ca.0 + sa.0 / 2.0, ca.1);
            vec![(x, y - 8.0), (x + 28.0, y - 8.0), (x + 28.0, y + 8.0), (x, y + 8.0)]
        } else if !lr {
            let down = cb.1 >= ca.1;
            let (sy, ty) = if down { (ca.1 + sa.1 / 2.0, cb.1 - sb.1 / 2.0) } else { (ca.1 - sa.1 / 2.0, cb.1 + sb.1 / 2.0) };
            if (ca.0 - cb.0).abs() < 1.0 {
                vec![(ca.0, sy), (cb.0, ty)]
            } else {
                let mid = (sy + ty) / 2.0;
                vec![(ca.0, sy), (ca.0, mid), (cb.0, mid), (cb.0, ty)]
            }
        } else {
            let right = cb.0 >= ca.0;
            let (sx, tx) = if right { (ca.0 + sa.0 / 2.0, cb.0 - sb.0 / 2.0) } else { (ca.0 - sa.0 / 2.0, cb.0 + sb.0 / 2.0) };
            if (ca.1 - cb.1).abs() < 1.0 {
                vec![(sx, ca.1), (tx, cb.1)]
            } else {
                let mid = (sx + tx) / 2.0;
                vec![(sx, ca.1), (mid, ca.1), (mid, cb.1), (tx, cb.1)]
            }
        };
        let la = if nodes[a].label.is_empty() { nodes[a].id.as_str() } else { nodes[a].label.as_str() };
        let lb = if nodes[b].label.is_empty() { nodes[b].id.as_str() } else { nodes[b].label.as_str() };
        html.push_str(&connector(&format!("{la} → {lb}"), &pts, e.dashed, e.thick, e.arrow));
        connectors += 1;
        if !e.label.is_empty() {
            let k = pts.len() / 2;
            let (p, q) = (pts[k.saturating_sub(1)], pts[k]);
            html.push_str(&label_html(&e.label, (p.0 + q.0) / 2.0, (p.1 + q.1) / 2.0));
        }
    }
    for (v, node) in nodes.iter().enumerate() {
        let (cx, cy) = center[v];
        let (bw, bh) = sizes[v];
        html.push_str(&box_html(node, cx - bw / 2.0, cy - bh / 2.0, bw, bh));
    }
    Built { kind, html, w: w.max(240.0), h: h.max(160.0), boxes: n, connectors }
}

fn sequence(body: &[&str]) -> Result<Built, String> {
    struct Msg {
        from: usize,
        to: usize,
        text: String,
        dashed: bool,
        arrow: bool,
    }
    enum Row {
        Msg(Msg),
        Note(usize, usize, String),
    }
    let mut parts: Vec<(String, String)> = Vec::new();
    let mut rows: Vec<Row> = Vec::new();
    let part = |id: &str, parts: &mut Vec<(String, String)>| -> usize {
        let id = id.trim();
        parts.iter().position(|p| p.0 == id).unwrap_or_else(|| {
            parts.push((id.to_owned(), id.to_owned()));
            parts.len() - 1
        })
    };
    for l in body {
        let low = l.to_ascii_lowercase();
        if let Some(r) = l.strip_prefix("participant ").or_else(|| l.strip_prefix("actor ")) {
            let (id, name) = r.split_once(" as ").map_or((r, r), |(a, b)| (a, b));
            let i = part(id, &mut parts);
            parts[i].1 = clean(name);
            continue;
        }
        if low.starts_with("note ") {
            if let Some((place, text)) = l[5..].split_once(':') {
                let who: Vec<usize> = place
                    .trim()
                    .trim_start_matches("right of")
                    .trim_start_matches("left of")
                    .trim_start_matches("over")
                    .split(',')
                    .map(|p| part(p, &mut parts))
                    .collect();
                let (a, b) = (*who.first().unwrap_or(&0), *who.last().unwrap_or(&0));
                rows.push(Row::Note(a.min(b), a.max(b), clean(text)));
            }
            continue;
        }
        if ["loop", "alt", "else", "opt", "par", "and", "end", "rect", "critical", "break", "autonumber", "activate", "deactivate", "title"].iter().any(|k| low.starts_with(k)) {
            continue;
        }
        let Some((arrow_part, text)) = l.split_once(':') else { continue };
        let tokens = [("-->>", true, true), ("->>", false, true), ("--)", true, true), ("-)", false, true), ("--x", true, true), ("-x", false, true), ("-->", true, false), ("->", false, false)];
        if let Some((tok, dashed, arrow)) = tokens.iter().find(|t| arrow_part.contains(t.0)) {
            let (a, b) = arrow_part.split_once(tok).unwrap_or(("", ""));
            let (a, b) = (a.trim().trim_end_matches(['+', '-']), b.trim().trim_start_matches(['+', '-']));
            let (from, to) = (part(a, &mut parts), part(b, &mut parts));
            rows.push(Row::Msg(Msg { from, to, text: clean(text), dashed: *dashed, arrow: *arrow }));
        }
    }
    if parts.is_empty() {
        return Err("the sequence diagram has no participants".into());
    }
    let col_w: Vec<f64> = parts.iter().map(|p| (text_w(&p.1, 14.0) + 40.0).max(120.0)).collect();
    let span: f64 = rows
        .iter()
        .filter_map(|r| if let Row::Msg(m) = r { Some(text_w(&m.text, 12.0) + 48.0) } else { None })
        .fold(160.0, f64::max)
        .min(360.0);
    let margin = 40.0;
    let mut xs = Vec::new();
    let mut x = margin;
    for w in &col_w {
        xs.push(x + w / 2.0);
        x += w.max(span);
    }
    let width = x + margin - (span - col_w.last().copied().unwrap_or(0.0)).max(0.0);
    let top = margin;
    let head_h = 44.0;
    let mut y = top + head_h + 36.0;
    let mut html = String::new();
    let mut connectors = 0;
    let mut body_html = String::new();
    for r in &rows {
        match r {
            Row::Msg(m) => {
                let (a, b) = (xs[m.from], xs[m.to]);
                if m.from == m.to {
                    body_html.push_str(&connector(&format!("{} → {}", parts[m.from].1, parts[m.to].1), &[(a, y), (a + 40.0, y), (a + 40.0, y + 22.0), (a + 2.0, y + 22.0)], m.dashed, false, m.arrow));
                    body_html.push_str(&label_html(&m.text, a + 40.0 + text_w(&m.text, 12.0) / 2.0 + 16.0, y + 4.0));
                    y += 22.0;
                } else {
                    let dir = if b > a { 1.0 } else { -1.0 };
                    body_html.push_str(&connector(&format!("{} → {}", parts[m.from].1, parts[m.to].1), &[(a, y), (b - dir * 2.0, y)], m.dashed, false, m.arrow));
                    body_html.push_str(&label_html(&m.text, (a + b) / 2.0, y - 16.0));
                }
                connectors += 1;
                y += 52.0;
            }
            Row::Note(a, b, text) => {
                let (l, rr) = (xs[*a] - 60.0, xs[*b] + 60.0);
                let w = (rr - l).max(text_w(text, 12.0) + 24.0);
                body_html.push_str(&format!(
                    "<p data-b-name=\"Note\" style=\"position: absolute; left: {:.0}px; top: {:.0}px; width: {w:.0}px; margin: 0px; padding: 6px 10px; box-sizing: border-box; background: #fff6d6; border: 1px solid #e8d48a; color: {INK}; font-size: 12px; line-height: 16px; text-align: center; {FONT}\">{}</p>",
                    (l + rr) / 2.0 - w / 2.0,
                    y - 12.0,
                    escape_text(text)
                ));
                y += 48.0;
            }
        }
    }
    let bottom = y;
    for (i, p) in parts.iter().enumerate() {
        html.push_str(&connector(&format!("Lifeline · {}", p.1), &[(xs[i], top + head_h), (xs[i], bottom)], true, false, false));
    }
    html.push_str(&body_html);
    for (i, p) in parts.iter().enumerate() {
        let w = col_w[i];
        html.push_str(&box_html(&Node { id: p.0.clone(), label: p.1.clone(), shape: Shape::Rect }, xs[i] - w / 2.0, top, w, head_h));
    }
    Ok(Built { kind: "sequence", html, w: width.max(320.0), h: bottom + margin, boxes: parts.len(), connectors })
}

fn journey(body: &[&str]) -> Result<Built, String> {
    let mut title = String::new();
    type Task = (String, u8, String);
    let mut sections: Vec<(String, Vec<Task>)> = Vec::new();
    for l in body {
        if let Some(t) = l.strip_prefix("title ") {
            title = clean(t);
        } else if let Some(s) = l.strip_prefix("section ") {
            sections.push((clean(s), Vec::new()));
        } else if let Some((task, rest)) = l.split_once(':') {
            let mut it = rest.splitn(2, ':');
            let score: u8 = it.next().unwrap_or("3").trim().parse().unwrap_or(3).clamp(1, 5);
            let who = it.next().unwrap_or("").trim().to_owned();
            if sections.is_empty() {
                sections.push((String::new(), Vec::new()));
            }
            if let Some(s) = sections.last_mut() {
                s.1.push((clean(task), score, who));
            }
        }
    }
    let tasks: usize = sections.iter().map(|s| s.1.len()).sum();
    if tasks == 0 {
        return Err("the journey has no tasks".into());
    }
    let (card_w, gap, margin) = (168.0, 16.0, 40.0);
    let title_h = if title.is_empty() { 0.0 } else { 44.0 };
    let band_y = margin + title_h;
    let chart_y = band_y + 44.0;
    let chart_h = 150.0;
    let card_y = chart_y + chart_h + 20.0;
    let mut html = String::new();
    if !title.is_empty() {
        html.push_str(&format!("<h2 data-b-name=\"Title\" style=\"position: absolute; left: {margin:.0}px; top: {margin:.0}px; margin: 0px; font-size: 22px; line-height: 28px; font-weight: 600; color: {INK}; {FONT}\">{}</h2>", escape_text(&title)));
    }
    let colours = ["#e5484d", "#f76b15", "#ffc53d", "#46a758", "#30a46c"];
    let mut x = margin;
    let mut pts = Vec::new();
    let mut boxes = 0;
    for (name, list) in &sections {
        let sw = list.len() as f64 * (card_w + gap) - gap;
        html.push_str(&format!(
            "<p data-b-name=\"Section · {}\" style=\"position: absolute; left: {x:.0}px; top: {band_y:.0}px; width: {sw:.0}px; margin: 0px; padding: 7px 12px; box-sizing: border-box; border-radius: 8px; background: {SOFT}; color: {INK}; font-size: 13px; line-height: 18px; font-weight: 600; {FONT}\">{}</p>",
            escape_attr(name),
            escape_text(name)
        ));
        for (task, score, who) in list {
            let cx = x + card_w / 2.0;
            let cy = chart_y + chart_h - (*score as f64 - 1.0) / 4.0 * (chart_h - 28.0) - 14.0;
            pts.push((cx, cy));
            let c = colours[(*score - 1) as usize];
            html.push_str(&format!("<div data-b-name=\"Score {score} · {}\" style=\"position: absolute; left: {:.0}px; top: {:.0}px; width: 28px; height: 28px; border-radius: 50%; background: {c}; display: flex; align-items: center; justify-content: center; color: #fff; font-size: 12px; font-weight: 600; {FONT}\">{score}</div>", escape_attr(task), cx - 14.0, cy - 14.0));
            html.push_str(&format!(
                "<div data-b-name=\"{}\" style=\"position: absolute; left: {x:.0}px; top: {card_y:.0}px; width: {card_w:.0}px; padding: 12px; box-sizing: border-box; border-radius: 10px; border: 1px solid #e3e4e8; background: {FILL}; {FONT}\"><p style=\"margin: 0px; font-size: 14px; line-height: 19px; font-weight: 500; color: {INK}\">{}</p><p style=\"margin: 6px 0px 0px; font-size: 12px; line-height: 16px; color: #6b6e76\">{}</p></div>",
                escape_attr(task),
                escape_text(task),
                escape_text(who)
            ));
            boxes += 1;
            x += card_w + gap;
        }
        x += gap;
    }
    let line = connector("Journey line", &pts, false, false, false);
    let w = x - gap + margin;
    Ok(Built { kind: "journey", html: line + &html, w, h: card_y + 96.0 + margin, boxes, connectors: 1 })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flowchart_shapes_links_and_labels() {
        let b = build("flowchart TD\n  A[Start] --> B{Signed in?}\n  B -->|yes| C(Home)\n  B -- no --> D([Sign in])\n  D -.-> B\n  C & D --> E((Done))").unwrap();
        assert_eq!(b.boxes, 5);
        assert_eq!(b.connectors, 6);
        assert!(b.html.contains("Signed in?") && b.html.contains(">yes<") && b.html.contains(">no<"));
        assert!(b.html.contains("data-b-name=\"Start → Signed in?\""));
        assert!(b.html.contains("stroke-dasharray"));
        assert!(b.w > 200.0 && b.h > 300.0, "{} × {}", b.w, b.h);
    }

    #[test]
    fn left_to_right_is_wider_than_tall() {
        let b = build("graph LR; A-->B; B-->C; C-->D").unwrap();
        assert!(b.w > b.h);
        assert_eq!(b.boxes, 4);
    }

    #[test]
    fn sequence_state_and_journey() {
        let s = build("sequenceDiagram\n participant A as Alice\n actor B as Bob\n A->>B: Hello\n B-->>A: Hi\n Note over A,B: Friends\n A->>A: Think").unwrap();
        assert_eq!((s.kind, s.boxes, s.connectors), ("sequence", 2, 3));
        assert!(s.html.contains("Lifeline · Alice") && s.html.contains("Friends"));

        let st = build("stateDiagram-v2\n [*] --> Idle\n Idle --> Loading : fetch\n Loading --> Idle : done\n Loading --> [*]").unwrap();
        assert_eq!(st.kind, "state");
        assert!(st.html.contains("data-b-name=\"Start\"") && st.html.contains("data-b-name=\"End\"") && st.html.contains(">fetch<"));

        let j = build("journey\n title Checkout\n section Browse\n  Find product: 5: Me\n  Compare: 3: Me\n section Pay\n  Enter card: 1: Me, Bank").unwrap();
        assert_eq!((j.kind, j.boxes), ("journey", 3));
        assert!(j.html.contains("Score 1 · Enter card"));
    }

    #[test]
    fn what_it_cannot_draw_is_refused() {
        assert!(build("pie\n \"a\": 1").is_err());
        assert!(build("").is_err());
        assert!(build("flowchart TD\n A[[x").is_err());
    }
}
