// SPDX-License-Identifier: AGPL-3.0-only
//! Scaling a layer or a frame with everything in it (D-264): type, spacing, corners, strokes and
//! shadows grow together, where resizing only changes the box.

use std::sync::OnceLock;

use regex::Regex;

use crate::model::{FrameBox, Kind};
use crate::ops::{Entries, Op, OpsRequest};
use crate::project::{Project, ProjectError, Result};

/// Lengths where a bare `var(--token)` is a length too.
const SIZES: &[&str] = &["font-size", "width", "height", "min-width", "min-height", "max-width", "max-height", "gap", "row-gap", "column-gap", "border-radius", "top", "left", "right", "bottom", "inset", "flex-basis"];
/// Where a layer stands in its parent: its own never scale, only those inside it.
const STANDS: &[&str] = &["top", "left", "right", "bottom", "inset", "margin", "margin-top", "margin-right", "margin-bottom", "margin-left"];

fn round(n: f64) -> String {
    let s = format!("{:.2}", n);
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}

fn times(v: &str, k: f64, units: &'static str) -> String {
    static ABS: OnceLock<Regex> = OnceLock::new();
    static REL: OnceLock<Regex> = OnceLock::new();
    let re = match units {
        "abs" => ABS.get_or_init(|| Regex::new(r"(^|[^\w.#-])(-?\d*\.?\d+)(px|rem|pt)\b").expect("a valid pattern")),
        _ => REL.get_or_init(|| Regex::new(r"(^|[^\w.#-])(-?\d*\.?\d+)(em|%)").expect("a valid pattern")),
    };
    re.replace_all(v, |c: &regex::Captures| format!("{}{}{}", &c[1], round(c[2].parse::<f64>().unwrap_or(0.0) * k), &c[3])).into_owned()
}

/// One declaration, `k` times as large. None when nothing in it is a length.
pub fn value(prop: &str, v: &str, k: f64) -> Option<String> {
    if v.contains("url(") || prop.starts_with("--") {
        return None;
    }
    let mut out = times(v, k, "abs");
    let token = v.trim();
    if token.starts_with("var(") && token.ends_with(')') && !token[4..].contains("var(") && (SIZES.contains(&prop) || prop.starts_with("padding") || prop.starts_with("margin") || prop.ends_with("-radius")) {
        out = format!("calc({token} * {})", round(k));
    }
    (out != v).then_some(out)
}

impl Project {
    /// Scales `ids` and all they hold by `k`. `extra` goes in the same step of undo (where a
    /// layer stands after a drag), and `at` moves frames.
    pub fn scale(&mut self, page_id: &str, ids: &[String], k: f64, at: &[(String, f64, f64)], extra: &[Op], origin: &str) -> Result<u32> {
        if !(0.05..=20.0).contains(&k) {
            return Err(ProjectError::Invalid("scale by 0.05 to 20".into()));
        }
        let mut work: Vec<(String, Vec<Op>, Option<FrameBox>)> = vec![];
        let mut n = 0;
        let pg = self.page(page_id)?;
        for root in ids {
            let Some(frame) = pg.frame_of(root) else { return Err(ProjectError::Invalid(pg.missing(root))) };
            // Inside another one that scales, it already does.
            let mut up = pg.parent(root).flatten();
            let mut inner = false;
            while let Some(p) = up {
                inner |= ids.contains(&p);
                up = pg.parent(&p).flatten();
            }
            if inner {
                continue;
            }
            let (mut ops, mut size) = (vec![], None);
            for id in pg.subtree(root) {
                let Some(d) = pg.node(&id) else { continue };
                let top = id == *root;
                n += 1;
                let mut styles: Vec<(String, Option<String>)> = d.style.iter().filter(|(p, _)| !(top && STANDS.contains(&p.as_str()))).filter_map(|(p, v)| Some((p.clone(), Some(value(p, v, k)?)))).collect();
                if top {
                    // Type that comes from outside grows here once; `em`s inside follow it.
                    let own = d.style.iter().find(|(p, _)| p == "font-size" || p == "font");
                    match own {
                        None => styles.push(("font-size".into(), Some(if d.kind == Kind::Frame { format!("{}px", round(16.0 * k)) } else { format!("{}em", round(k)) }))),
                        Some((p, v)) if !styles.iter().any(|(s, _)| s == p) => {
                            let v2 = times(v, k, "rel");
                            if v2 != *v {
                                styles.push((p.clone(), Some(v2)));
                            }
                        }
                        _ => {}
                    }
                    size = d.frame.map(|b| {
                        let (x, y) = at.iter().find(|a| a.0 == id).map_or((b.x, b.y), |a| (a.1, a.2));
                        FrameBox { x, y, w: (b.w * k).round().max(1.0), h: (b.h * k).round().max(1.0) }
                    });
                }
                if !styles.is_empty() {
                    ops.push(Op::SetStyles { id: id.clone(), styles: Entries(styles) });
                }
                let attrs: Vec<(String, Option<String>)> = d.attrs.iter().filter(|(a, _)| a == "width" || a == "height").filter_map(|(a, v)| Some((a.clone(), Some(round(v.trim_end_matches("px").parse::<f64>().ok()? * k))))).collect();
                if !attrs.is_empty() {
                    ops.push(Op::SetAttributes { id: id.clone(), attributes: Entries(attrs) });
                }
                if d.text.iter().any(|r| r.marks.get("span").is_some_and(|s| s.contains("px"))) {
                    let mut runs = d.text.clone();
                    for r in &mut runs {
                        if let Some(s) = r.marks.get_mut("span") {
                            *s = times(s, k, "abs");
                        }
                    }
                    ops.push(Op::SetText { id: id.clone(), text: None, runs: Some(runs) });
                }
                let link: Vec<(String, Option<String>)> = d.link.iter().filter(|(l, _)| l.starts_with("bp-")).map(|(l, v)| (l.clone(), Some(times(v, k, "abs")))).collect();
                if !link.is_empty() {
                    ops.push(Op::SetLink { ids: vec![id.clone()], link: Entries(link) });
                }
            }
            work.push((frame, ops, size));
        }
        if let Some(w) = work.first_mut() {
            w.1.extend(extra.iter().cloned());
        }
        self.as_one(page_id, origin, |p| {
            for (frame, ops, size) in work {
                if !ops.is_empty() {
                    p.apply_ops(page_id, &OpsRequest { frame: frame.clone(), rev: None, ops, mutation_id: None }, origin)?;
                }
                if let Some(b) = size {
                    p.update_frame(page_id, origin, &frame, b, None)?;
                }
            }
            Ok(())
        })?;
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::Position;

    #[test]
    fn lengths_grow_and_the_rest_stays() {
        let v = |p, s| value(p, s, 1.5);
        assert_eq!(v("padding", "8px 12px 0").as_deref(), Some("12px 18px 0"));
        assert_eq!(v("box-shadow", "0 2px 8px -1px rgba(0,0,0,.2)").as_deref(), Some("0 3px 12px -1.5px rgba(0,0,0,.2)"));
        assert_eq!(v("font", "600 20px/1.4 Inter").as_deref(), Some("600 30px/1.4 Inter"));
        assert_eq!(v("gap", "var(--space-4)").as_deref(), Some("calc(var(--space-4) * 1.5)"));
        for (p, s) in [("width", "100%"), ("line-height", "1.5"), ("color", "var(--ink)"), ("color", "#12px34"), ("background", "url(a-20px.png)"), ("flex", "1")] {
            assert_eq!(v(p, s), None, "{p}: {s}");
        }
    }

    #[test]
    fn a_frame_and_a_layer_scale_whole_in_one_step() {
        let tmp = tempfile::tempdir().unwrap();
        let mut p = Project::create(tmp.path(), "S").unwrap();
        let page = p.pages()[0].id.clone();
        let f = p.create_frame(&page, "user:local", None, FrameBox { x: 0.0, y: 0.0, w: 400.0, h: 300.0 }).unwrap();
        let html = r#"<div style="position: absolute; left: 10px; padding: 8px"><h1 style="font-size: 20px">Hi <span style="font-size: 10px">there</span></h1><p>Small</p></div>"#;
        p.apply_ops(&page, &OpsRequest { frame: f.clone(), rev: None, ops: vec![Op::InsertHtml { parent: f.clone(), html: html.into(), position: Position::Last }], mutation_id: None }, "agent:a").unwrap();
        let before = p.html(&page, &f, true).unwrap();
        let card = p.page(&page).unwrap().child_ids(Some(&f))[0].clone();
        p.scale(&page, &[card], 2.0, &[], &[], "agent:a").unwrap();
        let h = p.html(&page, &f, true).unwrap();
        for want in ["left: 10px", "padding: 16px", "font-size: 40px", "font-size: 20px", "font-size: 2em"] {
            assert!(h.contains(want), "{want} in {h}");
        }
        p.undo_latest(&page, "user:local").unwrap();
        p.scale(&page, std::slice::from_ref(&f), 0.5, &[(f.clone(), 50.0, 0.0)], &[], "agent:a").unwrap();
        let b = p.page(&page).unwrap().node(&f).unwrap().frame.unwrap();
        assert_eq!((b.x, b.w, b.h), (50.0, 200.0, 150.0));
        assert!(p.html(&page, &f, true).unwrap().contains("left: 5px"));
        p.undo_latest(&page, "user:local").unwrap();
        assert_eq!(p.html(&page, &f, true).unwrap(), before, "one step, the frame's size included");
        assert_eq!(p.page(&page).unwrap().node(&f).unwrap().frame.unwrap().w, 400.0);
    }
}
