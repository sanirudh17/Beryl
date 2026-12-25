// SPDX-License-Identifier: AGPL-3.0-only
//! Does the app look like the design (D-267)? Both are read with the same script at the same
//! width, texts are paired by what they say, and only what differs is told, in values an agent
//! can put in the code.

use serde_json::{Map, Value, json};

use super::frame;
use super::tools::{Ctx, Out, list, num, opt, req};

const LINES: &str = include_str!("lines.js");
/// Differences told one by one; the rest are counted.
const TOLD: usize = 30;
const EDGE: f64 = 900.0;

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or_default()
}
fn n(v: &Value, k: &str) -> f64 {
    v[k].as_f64().unwrap_or(0.0)
}
fn said(v: &Value) -> String {
    s(v, "text").to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ")
}

/// How far apart two colours are, the largest step of the three channels.
fn apart(a: &str, b: &str) -> f64 {
    let ch = |c: &str| -> Option<[i64; 3]> {
        let h = c.strip_prefix('#')?.get(..6)?;
        Some([0, 2, 4].map(|i| i64::from_str_radix(&h[i..i + 2], 16).unwrap_or(0)))
    };
    match (ch(a), ch(b)) {
        (Some(x), Some(y)) => (0..3).map(|i| (x[i] - y[i]).abs()).max().unwrap_or(0) as f64,
        _ => if a == b { 0.0 } else { 255.0 },
    }
}

/// Pairs texts that say the same, those said twice in the order they stand.
fn pair(design: &[Value], app: &[Value]) -> (Vec<(usize, usize)>, Vec<usize>, Vec<usize>) {
    let mut used = vec![false; app.len()];
    let (mut pairs, mut gone) = (vec![], vec![]);
    for (i, d) in design.iter().enumerate() {
        match (0..app.len()).find(|j| !used[*j] && said(&app[*j]) == said(d)) {
            Some(j) => {
                used[j] = true;
                pairs.push((i, j));
            }
            None => gone.push(i),
        }
    }
    let extra = (0..app.len()).filter(|j| !used[*j]).collect();
    (pairs, gone, extra)
}

/// What differs in one text. `before` is the pair above it, so one moved section is told once
/// instead of for everything under it.
fn differ(d: &Value, a: &Value, before: Option<(&Value, &Value)>) -> Map<String, Value> {
    let mut m = Map::new();
    let mut put = |k: &str, x: Value, y: Value| drop(m.insert(k.to_owned(), json!([x, y])));
    if (n(d, "size") - n(a, "size")).abs() >= 0.75 {
        put("font-size", d["size"].clone(), a["size"].clone());
    }
    if (n(d, "weight") - n(a, "weight")).abs() >= 100.0 {
        put("font-weight", d["weight"].clone(), a["weight"].clone());
    }
    if !s(d, "font").eq_ignore_ascii_case(s(a, "font")) {
        put("font-family", d["font"].clone(), a["font"].clone());
    }
    if apart(s(d, "color"), s(a, "color")) > 10.0 {
        put("color", d["color"].clone(), a["color"].clone());
    }
    if (n(d, "spacing") - n(a, "spacing")).abs() > 0.3 {
        put("letter-spacing", d["spacing"].clone(), a["spacing"].clone());
    }
    if d["line"].is_number() && a["line"].is_number() && (n(d, "line") - n(a, "line")).abs() > 2.0 && (n(d, "size") - n(a, "size")).abs() < 0.75 {
        put("line-height", d["line"].clone(), a["line"].clone());
    }
    let (x, y) = (&d["box"], &a["box"]);
    match (x.is_object(), y.is_object()) {
        (true, true) => {
            let none = |v: &Value| if v.is_null() { json!("none") } else { v.clone() };
            if (n(x, "radius") - n(y, "radius")).abs() > 1.0 {
                put("border-radius", x["radius"].clone(), y["radius"].clone());
            }
            if x["fill"] != y["fill"] && apart(s(x, "fill"), s(y, "fill")) > 10.0 {
                put("background", none(&x["fill"]), none(&y["fill"]));
            }
            if x["border"] != y["border"] && (x["border"].is_null() || y["border"].is_null()) {
                put("border", none(&x["border"]), none(&y["border"]));
            }
            if (n(x, "h") - n(y, "h")).abs() > 3.0 {
                put("box height", x["h"].clone(), y["h"].clone());
            }
        }
        (true, false) => put("box", json!("has one"), json!("none")),
        (false, true) => put("box", json!("none"), json!("has one")),
        _ => {}
    }
    if (n(d, "x") - n(a, "x")).abs() > 4.0 {
        // A shift shared with the text above is that one's to tell.
        if before.is_none_or(|(e, b)| ((n(d, "x") - n(e, "x")) - (n(a, "x") - n(b, "x"))).abs() > 4.0) {
            put("from the left", d["x"].clone(), a["x"].clone());
        }
    }
    match before {
        Some((e, b)) => {
            let (g, h) = (n(d, "y") - n(e, "y") - n(e, "h"), n(a, "y") - n(b, "y") - n(b, "h"));
            if (g - h).abs() > 4.0 {
                put("space above", json!(g), json!(h));
            }
        }
        None if (n(d, "y") - n(a, "y")).abs() > 4.0 => put("from the top", d["y"].clone(), a["y"].clone()),
        None => {}
    }
    m
}

/// The report on two readings.
fn report(design: &[Value], app: &[Value]) -> Value {
    let (pairs, gone, extra) = pair(design, app);
    let mut diffs = vec![];
    for (k, (i, j)) in pairs.iter().enumerate() {
        let before = k.checked_sub(1).map(|p| (&design[pairs[p].0], &app[pairs[p].1]));
        let m = differ(&design[*i], &app[*j], before);
        if !m.is_empty() {
            diffs.push(json!({"id": design[*i]["id"], "text": s(&design[*i], "text").chars().take(60).collect::<String>(), "design, app": m}));
        }
    }
    let texts = |src: &[Value], l: &[usize]| l.iter().take(20).map(|i| json!(s(&src[*i], "text").chars().take(80).collect::<String>())).collect::<Vec<_>>();
    let mut out = json!({"texts": design.len(), "same": pairs.len() - diffs.len(), "different": diffs.iter().take(TOLD).collect::<Vec<_>>()});
    if diffs.len() > TOLD {
        out["more"] = json!(diffs.len() - TOLD);
    }
    if !gone.is_empty() {
        out["missing in the app"] = json!(texts(design, &gone));
    }
    if !extra.is_empty() {
        out["only in the app"] = json!(texts(app, &extra));
    }
    out
}

pub async fn check(ctx: &Ctx, project: &str, page: &str, a: &Value) -> Result<Out, String> {
    let f = req(a, "frame")?;
    let mcp = ctx.mcp();
    let base = match opt(a, "url") {
        // Another address on this computer, for an app Beryl did not start.
        Some(u) => {
            let url = tauri::Url::parse(&u).map_err(|e| format!("{u} is not an address: {e}"))?;
            if !matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]")) && !mcp.ask(&ctx.app, &ctx.client, "Compare the design with this web page?".into(), u.clone()).await {
                return Err("the user did not allow opening that page".into());
            }
            u
        }
        None => crate::devserver::ensure(&ctx.ws(), project, mcp.full_access(&ctx.app, &ctx.client)).await?,
    };
    let url = crate::devserver::at(&base, opt(a, "path").as_deref())?;
    let (loaded, doc) = frame::load(&ctx.app, project, page, &f, 1.0).await?;
    let design = frame::eval(&loaded, &format!("{LINES}; return out;"), &Value::Null).await?;
    let picture = loaded.capture().await?;
    drop(loaded);
    let width = num(a, "width").unwrap_or(doc.w).clamp(240.0, 2560.0) as u32;
    let script = format!("(() => {{ const d = document; {LINES}; return JSON.stringify(out) }})()");
    let (app, shot) = crate::devserver::read(&ctx.app, &url, width, doc.h.clamp(240.0, 4000.0) as u32, &script).await?;
    let shot = frame::on_white(&shot)?;
    let ignore: Vec<String> = list(a, "ignore").iter().map(|t| t.to_lowercase()).collect();
    let keep = |v: &Value| v.as_array().into_iter().flatten().filter(|l| !ignore.iter().any(|i| said(l).contains(i))).cloned().collect::<Vec<_>>();
    let mut out = report(&keep(&design), &keep(&app));
    out["looks alike"] = json!(format!("{}%", crate::devserver::similarity(&picture, &shot)?));
    out["next"] = json!("Each value is [design, app]. Fix the app's code (or the design, if the app is right), then check again.");
    if a.get("pictures").and_then(Value::as_bool) == Some(false) {
        return Ok(Out::Json(out));
    }
    let pngs = vec![frame::shrink(&picture, EDGE)?, frame::shrink(&shot, EDGE)?];
    Ok(Out::Images { pngs, note: format!("{out}\nPictures: the design, then the app.") })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str, y: f64, more: Value) -> Value {
        let mut v = json!({"id": text, "text": text, "x": 20, "y": y, "w": 100, "h": 20, "size": 16.0, "weight": 400, "font": "Inter", "color": "#111111", "line": 24.0, "spacing": 0, "box": null});
        for (k, x) in more.as_object().unwrap() {
            v[k] = x.clone();
        }
        v
    }

    #[test]
    fn only_what_differs_is_told_and_a_moved_section_once() {
        let d = [line("Title", 20.0, json!({"size": 32.0})), line("Buy", 80.0, json!({"box": {"fill": "#0055ff", "radius": 8, "h": 40, "border": null}})), line("Terms", 140.0, json!({})), line("Gone", 200.0, json!({}))];
        let a = [line("Title", 20.0, json!({"size": 28.0, "color": "#131313"})), line("buy ", 110.0, json!({"box": {"fill": "#0055ff", "radius": 4, "h": 40, "border": null}})), line("Terms", 170.0, json!({})), line("New", 240.0, json!({}))];
        let r = report(&d, &a);
        assert_eq!((&r["texts"], &r["same"]), (&json!(4), &json!(1)), "{r}");
        assert_eq!(r["different"][0]["design, app"], json!({"font-size": [32.0, 28.0]}));
        assert_eq!(r["different"][1]["design, app"], json!({"border-radius": [8, 4], "space above": [40.0, 70.0]}));
        assert_eq!((&r["missing in the app"], &r["only in the app"]), (&json!(["Gone"]), &json!(["New"])));
    }
}
