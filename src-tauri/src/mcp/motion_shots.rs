// SPDX-License-Identifier: AGPL-3.0-only
//! `watch_motion` (D-272): a frame's own motion as pictures at chosen moments, so an agent sees
//! what it animated. Screenshots show every animation at its end; here that rule is taken out and
//! each animation is held at the asked time.

use serde_json::{Value, json};

use super::frame;
use super::tools::{Ctx, Out};

/// Lets the animations go, and lists them: who moves, when, and which properties.
const START: &str = r#"
for (const sheet of d.styleSheets) for (let i = sheet.cssRules.length - 1; i >= 0; i--) {
  const r = sheet.cssRules[i];
  if (r.selectorText?.startsWith('*') && r.style?.animationDelay === '-60s') sheet.deleteRule(i);
}
d.body.offsetWidth;
const list = d.getAnimations({ subtree: true }).filter((a) => a.animationName && a.effect?.target);
d.defaultView.__moves = list;
return list.map((a) => {
  const t = a.effect.getComputedTiming(), el = a.effect.target;
  const props = new Set(a.effect.getKeyframes().flatMap((k) => Object.keys(k)).filter((k) => !['offset', 'computedOffset', 'easing', 'composite'].includes(k)));
  return { id: el.closest('[data-b-id]')?.getAttribute('data-b-id'), name: el.getAttribute('data-b-name') || undefined, motion: a.animationName, from: Math.round(t.delay), to: Math.round(t.delay + Number(t.duration)), loops: t.iterations === Infinity || undefined, props: [...props] };
});
"#;
const SEEK: &str = "for (const a of d.defaultView.__moves) { a.pause(); a.currentTime = arg; } return true;";

pub async fn watch(ctx: &Ctx, project: &str, page: &str, f: &str, id: &str, a: &Value) -> Result<Out, String> {
    let (loaded, doc) = frame::load(&ctx.app, project, page, f, 1.0).await?;
    let moves = frame::eval(&loaded, START, &Value::Null).await?;
    let list = moves.as_array().cloned().unwrap_or_default();
    if list.is_empty() {
        return Err("nothing moves in this frame: give a layer an `animation` first (list_motions, add_motion)".into());
    }
    let end = list.iter().filter_map(|m| m["to"].as_f64()).fold(0.0, f64::max).max(1.0);
    let n = a.get("frames").and_then(Value::as_u64).unwrap_or(6).clamp(2, 12);
    let mut at: Vec<f64> = a.get("at").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_f64).filter(|t| t.is_finite() && *t >= 0.0).take(12).collect();
    if at.is_empty() {
        at = (0..n).map(|i| (end * i as f64 / (n - 1) as f64).round()).collect();
    }
    // A layer is shown with some room, since it may move out of its own box.
    let (x, y, w, h) = if id == f {
        (0.0, 0.0, doc.w, doc.h)
    } else {
        frame::eval(&loaded, SEEK, &json!(end)).await?;
        let r = frame::eval(&loaded, frame::RECT, &json!(id)).await?;
        let g = |k: &str| r[k].as_f64().ok_or_else(|| format!("{id} is not rendered (hidden or empty)"));
        let (x, y, w, h) = (g("x")?, g("y")?, g("w")?, g("h")?);
        let pad = (w.max(h) * 0.15).clamp(24.0, 120.0);
        let (l, t) = ((x - pad).max(0.0), (y - pad).max(0.0));
        (l, t, ((x + w + pad).min(doc.w) - l).max(1.0), ((y + h + pad).min(doc.h) - t).max(1.0))
    };
    let scale = (560.0 / w.max(h)).min(1.5);
    let mut pngs = Vec::new();
    for t in &at {
        frame::eval(&loaded, SEEK, &json!(t)).await?;
        loaded.painted().await?;
        pngs.push(loaded.capture_clip(x, y, w, h, scale).await?);
    }
    Ok(Out::Images { pngs, note: json!({"at": at, "ms": end, "moves": list}).to_string() })
}
