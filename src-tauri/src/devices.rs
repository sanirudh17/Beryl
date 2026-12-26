// SPDX-License-Identifier: AGPL-3.0-only
//! Device mockups (D-280): a frame linked to a device is drawn inside its body, live on the canvas
//! (`src/canvas/devices.ts`) and here in exported pictures, from the same numbers. The status bar
//! is different: it is an ordinary layer in the frame, so its time and colours can be edited.

use std::collections::HashMap;
use std::sync::OnceLock;

use serde::Deserialize;

use crate::mcp::frame::FrameDoc;

/// The body's colour and the lighter line around its edge (`.device-body` in base.css).
const BODY: &str = "#17171a";
const EDGE: &str = "#3c3c42";
/// The name that marks the status bar's layer.
pub const BAR: &str = "Status bar";

#[derive(Debug, Clone, Deserialize)]
struct Hole {
    w: f64,
    h: f64,
    top: f64,
}

#[derive(Debug, Clone, Deserialize)]
struct Spec {
    screen: f64,
    bezel: f64,
    radius: f64,
    hole: Option<Hole>,
    bar: f64,
}

fn spec(id: &str) -> Option<&'static Spec> {
    static S: OnceLock<HashMap<String, Spec>> = OnceLock::new();
    S.get_or_init(|| serde_json::from_str(include_str!("../../src/canvas/devices.json")).expect("devices.json is valid")).get(id)
}

/// What a frame of this size most likely is (`likelyDevice` in devices.ts).
pub fn likely(w: f64, h: f64) -> &'static str {
    let short = w.min(h);
    if short >= 600.0 {
        "tablet"
    } else if short == 412.0 || short == 360.0 {
        "android"
    } else {
        "iphone"
    }
}

/// How much of a frame's top the status bar covers.
pub fn bar_height(id: &str, w: f64, h: f64) -> f64 {
    spec(id).map_or(0.0, |s| (s.bar * w.min(h) / s.screen).round())
}

/// Puts the device's body around a frame's document, for a picture of both.
pub fn around(doc: &mut FrameDoc, id: &str) {
    let Some(s) = spec(id) else { return };
    let (w, h) = (doc.w, doc.h);
    let k = w.min(h) / s.screen;
    let (b, r) = (s.bezel * k, s.radius * k);
    let hole = s.hole.as_ref().map_or(String::new(), |o| {
        let (hw, hh, top) = (o.w * k, o.h * k, o.top * k);
        let (x, y, hw, hh) = if w > h { (top, (h - hw) / 2.0, hh, hw) } else { ((w - hw) / 2.0, top, hw, hh) };
        format!("body::after{{content:'';position:absolute;z-index:2147483647;left:{x}px;top:{y}px;width:{hw}px;height:{hh}px;border-radius:{}px;background:#000}}", hw.min(hh))
    });
    let css = format!(
        "<style>html{{width:{}px;height:{}px;background:transparent!important}}body{{position:absolute!important;left:{b}px;top:{b}px;width:{w}px!important;height:{h}px!important;margin:0!important;border-radius:{r}px;overflow:visible!important;box-shadow:0 0 0 {}px {BODY},0 0 0 {b}px {EDGE}}}body>*:first-child{{border-radius:{r}px}}{hole}</style></head>",
        w + b * 2.0,
        h + b * 2.0,
        b - (1.5 * k).max(1.0),
    );
    doc.html = doc.html.replacen("</head>", &css, 1);
    doc.w = w + b * 2.0;
    doc.h = h + b * 2.0;
}

/// A status bar as one layer over the frame's top, sized for the frame.
pub fn status_bar(id: &str, w: f64, h: f64, time: Option<&str>, light_text: bool) -> String {
    let k = spec(id).map_or(1.0, |s| w.min(h) / s.screen);
    let px = |n: f64| format!("{}px", (n * k * 100.0).round() / 100.0);
    let ink = if light_text { "#ffffff" } else { "#000000" };
    let time: String = time.unwrap_or(if id == "android" { "9:30" } else { "9:41" }).chars().filter(|c| !matches!(c, '<' | '>' | '&' | '"')).take(12).collect();
    let icon = |name: &str, iw: f64, ih: f64, body: &str| format!("<svg data-b-name=\"{name}\" width=\"{}\" height=\"{}\" viewBox=\"0 0 {iw} {ih}\" fill=\"currentColor\" aria-hidden=\"true\">{body}</svg>", px(iw), px(ih));
    let wifi = icon("Wi-Fi", 17.0, 12.0, "<path d=\"M8.5 2.6c2.3 0 4.5.9 6.1 2.5.1.1.3.1.4 0l1.2-1.2c.1-.1.1-.3 0-.4a11 11 0 0 0-15.4 0c-.1.1-.1.3 0 .4L2 5.1c.1.1.3.1.4 0a8.8 8.8 0 0 1 6.1-2.5Z\"/><path d=\"M8.5 6.5c1.3 0 2.5.5 3.4 1.3.1.1.3.1.4 0l1.2-1.2c.1-.1.1-.3 0-.4a7.3 7.3 0 0 0-10 0c-.1.1-.1.3 0 .4l1.2 1.2c.1.1.3.1.4 0 .9-.8 2.1-1.3 3.4-1.3Z\"/><path d=\"M10.8 9.1c.1-.1.1-.3 0-.4a3.6 3.6 0 0 0-4.6 0c-.1.1-.1.3 0 .4l2.1 2.1c.1.1.3.1.4 0l2.1-2.1Z\"/>");
    let signal = icon("Signal", 18.0, 12.0, "<rect x=\"0\" y=\"8\" width=\"3\" height=\"4\" rx=\"1\"/><rect x=\"5\" y=\"5.5\" width=\"3\" height=\"6.5\" rx=\"1\"/><rect x=\"10\" y=\"3\" width=\"3\" height=\"9\" rx=\"1\"/><rect x=\"15\" y=\"0\" width=\"3\" height=\"12\" rx=\"1\"/>");
    let battery = if id == "android" {
        icon("Battery", 8.0, 14.0, "<path d=\"M2.5 1.2V.8c0-.4.3-.8.8-.8h1.4c.5 0 .8.4.8.8v.4h1.2c.7 0 1.3.6 1.3 1.3v10.2c0 .7-.6 1.3-1.3 1.3H1.3C.6 14 0 13.4 0 12.7V2.5c0-.7.6-1.3 1.3-1.3h1.2Z\"/>")
    } else {
        icon("Battery", 27.0, 13.0, "<rect x=\".5\" y=\".5\" width=\"23\" height=\"12\" rx=\"3.8\" fill=\"none\" stroke=\"currentColor\" stroke-opacity=\".4\"/><path d=\"M25 4.5v4c.8-.3 1.3-1.1 1.3-2s-.5-1.7-1.3-2Z\" fill-opacity=\".45\"/><rect x=\"2\" y=\"2\" width=\"20\" height=\"9\" rx=\"2.5\"/>")
    };
    // Height, sides, nudge down, type size, weight, face.
    let (bar, l, r, down, size, weight, face) = match id {
        "android" => (48.0, 24.0, 24.0, 4.0, 14.0, 500, "Roboto, 'Google Sans', sans-serif"),
        "tablet" => (24.0, 20.0, 20.0, 0.0, 12.0, 600, "'SF Pro Text', -apple-system, Inter, sans-serif"),
        _ => (54.0, 52.0, 34.0, 6.0, 17.0, 600, "'SF Pro Text', -apple-system, Inter, sans-serif"),
    };
    let icons = if id == "tablet" { format!("{wifi}{battery}") } else if id == "android" { format!("{wifi}{signal}{battery}") } else { format!("{signal}{wifi}{battery}") };
    format!(
        "<div data-b-name=\"{BAR}\" style=\"position: absolute; top: 0; left: 0; right: 0; z-index: 30; display: flex; align-items: center; justify-content: space-between; height: {}; padding: {} {} 0 {}; box-sizing: border-box; color: {ink}; font-family: {face}; font-size: {}; font-weight: {weight}; line-height: 1.3; letter-spacing: 0\"><span data-b-name=\"Time\">{time}</span><div data-b-name=\"Icons\" style=\"display: flex; align-items: center; gap: {}\">{icons}</div></div>",
        px(bar), px(down), px(r), px(l), px(size), px(6.0),
    )
}

/// The status bar's markup, for the inspector's switch.
#[tauri::command]
#[specta::specta]
pub fn device_status_bar(device: String, w: f64, h: f64, light_text: bool) -> String {
    status_bar(&device, w, h, None, light_text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_status_bar_is_a_clean_layer_and_the_body_wraps_the_frame() {
        for id in ["iphone", "android", "tablet"] {
            let html = status_bar(id, 393.0, 852.0, Some("10:<08"), true);
            let r = beryl_core::sanitize::parse(&html);
            assert!(r.dropped.is_empty(), "{id}: {:?}", r.dropped);
            assert!(html.contains("10:08") && html.contains(BAR));
        }
        let mut d = FrameDoc { html: "<html><head></head><body></body></html>".into(), w: 393.0, h: 852.0, stills: None };
        around(&mut d, "iphone");
        assert_eq!((d.w, d.h), (415.0, 874.0));
        assert!(d.html.contains("body::after"));
        around(&mut d, "toaster");
        assert_eq!(d.w, 415.0);
        assert_eq!((likely(393.0, 852.0), likely(412.0, 923.0), likely(1194.0, 834.0)), ("iphone", "android", "tablet"));
    }
}
