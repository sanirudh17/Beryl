// SPDX-License-Identifier: AGPL-3.0-only
//! Curated open-source design kits and zero-JS HTML/CSS pattern blueprints for Beryl's canvas
//! and MCP tools (`list_design_kits`, `get_design_pattern`).
//!
//! Draws on public design systems and craft guides: Keyline & Frost UI, Apple HIG & Emil
//! Kowalski's apple-design / Motion, shadcn/ui & HeroUI & Vercel ui-sdk, OpenUI & OpenDashboards,
//! AI Canvas, Agentation / React Grab / Paper Mirror handoff workflows, and Solid Glass. See NOTICE.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use specta::Type;

mod bklit;
mod editorial;
mod effects;

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DesignKit {
    pub id: String,
    pub name: String,
    pub category: String,
    pub summary: String,
    pub inspiration: String,
    pub rules: Vec<String>,
    pub pattern_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DesignPatternMeta {
    pub id: String,
    pub kit_id: String,
    pub name: String,
    pub category: String,
    pub summary: String,
    pub default_width: f64,
    pub default_height: f64,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DesignPatternPayload {
    pub id: String,
    pub kit_id: String,
    pub name: String,
    pub theme: String,
    pub default_width: f64,
    pub default_height: f64,
    pub html: String,
}

struct PatternDef {
    id: &'static str,
    kit_id: &'static str,
    name: &'static str,
    category: &'static str,
    summary: &'static str,
    w: f64,
    h: f64,
    tags: &'static [&'static str],
    light_html: &'static str,
    dark_html: &'static str,
}

fn bundled_kits() -> Vec<DesignKit> {
    vec![
        DesignKit {
            id: "bklit-charts".into(),
            name: "Bklit charts".into(),
            category: "data".into(),
            summary: "Eight finished charts from Bklit UI in light and dark: area, bar, line, pie, ring, radar, candlestick and composed, with quiet dashed grids and rounded marks.".into(),
            inspiration: "Bklit UI (bklit.com, bklit/bklit-ui, MIT)".into(),
            rules: vec![
                "Replace the sample data with the design's own: keep the scale honest (the grid starts at zero for bars) and change labels with set_text.".into(),
                "One chart per card; the legend stays beside or under it, never over the drawing.".into(),
                "Two series at most in one colour pair (indigo and amber here); a third series gets its own chart.".into(),
            ],
            pattern_ids: ["area-chart", "bar-chart", "line-chart", "pie-chart", "ring-chart", "radar-chart", "candlestick-chart", "composed-chart"]
                .iter()
                .map(|s| format!("bklit-{s}"))
                .collect(),
        },
        DesignKit {
            id: "keyline-frost".into(),
            name: "Keyline & Frost UI".into(),
            category: "surfaces".into(),
            summary: "1 px specular keylines, frosted translucent layers, subtle dark rim light, and strict DESIGN.md token discipline.".into(),
            inspiration: "Keyline (Mihirmodi27/keyline) & Frost UI (ui.modimihir.com)".into(),
            rules: vec![
                "Use 1 px translucent keylines (rgba(255,255,255,0.09) on dark, rgba(15,23,42,0.08) on light) instead of heavy borders.".into(),
                "Top rim highlight inset 0 1px 0 rgba(255,255,255,0.12) lifts dark frosted glass surfaces without muddy shadows.".into(),
                "Keep backdrop-filter blur to 16-24 px and place frosted surfaces over rich tonal grounds or imagery.".into(),
            ],
            pattern_ids: vec!["frost-glass-nav".into(), "frost-bento-card".into()],
        },
        DesignKit {
            id: "apple-hig".into(),
            name: "Apple HIG & Motion".into(),
            category: "interaction".into(),
            summary: "Concentric corner radii, calm grouped lists, optical alignment, tactile press scale, and spring-derived motion specs.".into(),
            inspiration: "Apple Human Interface Guidelines, Emil Kowalski (emilkowalski/skills), Motion (motion.dev)".into(),
            rules: vec![
                "Concentric corners: inner radius = outer radius - padding (e.g. 18 px sheet with 6 px inset holds 12 px rows).".into(),
                "Optical centring: nudge leading icons 2 px toward the edge; use tabular-nums on every updating value.".into(),
                "Document spring physics (e.g. stiffness 420, damping 32, mass 0.9; 150-240 ms) and press scale 0.97.".into(),
            ],
            pattern_ids: vec!["hig-grouped-sheet".into(), "hig-action-pill".into()],
        },
        DesignKit {
            id: "shadcn-ui-sdk".into(),
            name: "shadcn/ui · HeroUI · ui-sdk".into(),
            category: "components".into(),
            summary: "Accessible, composable product UI primitives with keyboard focus rings, clear hierarchy, and honest states.".into(),
            inspiration: "shadcn/ui, HeroUI (heroui-inc/heroui), Vercel ui-sdk (vercel-labs/ui)".into(),
            rules: vec![
                "Height ladder: 32 px sm, 36 px md, 40 px lg controls with consistent 8-10 px horizontal rhythm.".into(),
                "Pair primary actions (high-contrast ink or accent) with quiet secondary/ghost controls; never two competing primaries.".into(),
                "Include visible keyboard shortcuts, labels, and explicit disabled/focus/selected states.".into(),
            ],
            pattern_ids: vec!["shadcn-command-dialog".into(), "heroui-pricing-tier".into()],
        },
        DesignKit {
            id: "openui-dashboards".into(),
            name: "OpenUI & OpenDashboards".into(),
            category: "data".into(),
            summary: "Operational KPI strips, crisp pure-SVG area and sparkline charts, and dense tabular analytics views.".into(),
            inspiration: "OpenUI (thesysdev/openui) & OpenDashboards (thesysdev/opendashboards)".into(),
            rules: vec![
                "Every number uses font-variant-numeric: tabular-nums; right-align numeric table columns.".into(),
                "Draw charts as clean inline SVG with calm gridlines at 6-8% ink and a single accent series.".into(),
                "Pair headline metrics with explicit period deltas (+12.4% vs 30d) instead of unlabelled digits.".into(),
            ],
            pattern_ids: vec!["openui-kpi-strip".into(), "openui-area-chart-card".into(), "openui-data-table".into()],
        },
        DesignKit {
            id: "aicanvas-blocks".into(),
            name: "AI Canvas Editorial Blocks".into(),
            category: "marketing".into(),
            summary: "Asymmetric editorial heroes, balanced display typography, and paced bento showcases without generic templates.".into(),
            inspiration: "AI Canvas (aicanvas-me/aicanvas)".into(),
            rules: vec![
                "Lead with left-aligned editorial type (text-wrap: balance, -0.03em tracking) rather than centred stacks.".into(),
                "Vary card spans in bento grids (2+1 or 7/5 split) so one signature visual leads.".into(),
                "Ground every section with generous 48-72 px breathing room and specific, believable copy.".into(),
            ],
            pattern_ids: vec!["aicanvas-editorial-hero".into(), "aicanvas-bento-grid".into()],
        },
        DesignKit {
            id: "borderless-editorial".into(),
            name: "Borderless editorial".into(),
            category: "marketing".into(),
            summary: "Page sections with no cards: a hero, features, a quote, pricing and a footer set apart by space, hairlines and a serif display face. The way out of card soup.".into(),
            inspiration: "Editorial print layout: ruled lists, hanging punctuation, one italic accent".into(),
            rules: vec![
                "Separate with space first, a 1 px hairline second (the ink at 14%), and never a box; a section that needs a box is a different section.".into(),
                "One serif display face (Newsreader here) for headings, names and prices; the text face for everything you read; one italic phrase per heading at most.".into(),
                "One accent colour, used once or twice a section (the italic phrase, a label); one solid button per section, links underlined.".into(),
                "Keep every block on the section's edges: rules and rows run the full content width, never past it.".into(),
            ],
            pattern_ids: ["hero", "features", "quote", "pricing", "footer"].iter().map(|s| format!("editorial-{s}")).collect(),
        },
        DesignKit {
            id: "agent-handoff".into(),
            name: "Agentation · Grab · Mirror".into(),
            category: "handoff".into(),
            summary: "Design-to-code handoff cards, live element grabbing into agent prompts, and live Paper Mirror browser previews.".into(),
            inspiration: "Agentation (benjitaylor/agentation), React Grab (aidenybai/react-grab), Paper Mirror (@adrianmg/paper-mirror)".into(),
            rules: vec![
                "Name semantic layers with data-b-name so Grab for Agent emits clear element paths and styles.".into(),
                "Attach token and spacing callouts directly alongside components for zero-ambiguity code implementation.".into(),
                "Use mirror_frame to inspect live HTML/CSS in a real browser viewport alongside the canvas.".into(),
            ],
            pattern_ids: vec!["handoff-spec-card".into()],
        },
        DesignKit {
            id: "solid-glass".into(),
            name: "Solid Glass".into(),
            category: "surfaces".into(),
            summary: "Glass that reads solid from afar: smoked panes whose material is all at the edge (a line of light on top, a hairline round, a shade pulled down), three thicknesses, one chosen state. Built for AI apps.".into(),
            inspiration: "Solid Glass by DeepLethe (deeplethe/solid-glass, MIT)".into(),
            rules: vec![
                "Depth is thickness, not lighter or darker fills: panel (thinnest) < card < popover (thickest, nearly opaque).".into(),
                "Nothing is done to the face; the edge is everything: inset 0 1px 0 rim light, inset 0 0 0 1px inner line, 0 0 0 1px hairline, a narrow shade pulled downward.".into(),
                "Hovered, chosen and open share one state: a faint clear tint, a line of light along the top, a hairline. No gradient, no shadow.".into(),
                "The primary button is the most solid pane: the ink colour at 86-88 %, a line of light on top and shade along the bottom. Fields and grooves light the other way.".into(),
                "Motion means something is running; hue means it finished. Nothing moves to decorate.".into(),
            ],
            pattern_ids: vec![
                "sg-card".into(),
                "sg-menu".into(),
                "sg-composer".into(),
                "sg-ask-card".into(),
                "sg-tool-steps".into(),
                "sg-agent-workspace".into(),
            ],
        },
        DesignKit {
            id: "effects".into(),
            name: "Effects".into(),
            category: "motion".into(),
            summary: "Motion and surface effects from the MIT component libraries, rebuilt as plain HTML and CSS: border beam, text shimmer, marquee, spotlight, thinking orb, shimmer button, dot field, perspective grid, blur-in headline, texture card, dynamic island, brushed metal.".into(),
            inspiration: "Magic UI (magicuidesign/magicui), Motion Primitives (ibelick/motion-primitives), Cult UI (nolly-studio/cult-ui), libraries.dev (Jakub Antalik): all MIT".into(),
            rules: vec![
                "One effect per screen, on the thing that matters (the live item, the main action, the key number); everything around it stays still.".into(),
                "Loops are slow and quiet (2-9 s), entrances play once (under 800 ms), and nothing moves layout: transform, opacity, clip-path and background-position only.".into(),
                "Adapt the colours to the design's tokens; an effect in the library's demo colours reads as pasted.".into(),
                "In code, install the original from its library (canvas_guide(\"ui-libraries\")) instead of copying the canvas CSS.".into(),
            ],
            pattern_ids: effects::EFFECTS.iter().map(|p| p.id.into()).collect(),
        },
    ]
}

const PATTERNS: &[PatternDef] = &[
    PatternDef {
        id: "frost-glass-nav",
        kit_id: "keyline-frost",
        name: "Frost Keyline Navbar",
        category: "surfaces",
        summary: "Floating 1 px specular-keyline frosted navigation bar with brand mark, links and primary CTA.",
        w: 960.0,
        h: 72.0,
        tags: &["nav", "navbar", "glass", "frost", "keyline", "header"],
        light_html: r##"<nav data-b-name="Frost navbar" style="display:flex;align-items:center;justify-content:space-between;gap:24px;padding:12px 16px 12px 20px;border-radius:16px;background:rgba(255,255,255,0.78);backdrop-filter:blur(20px);border:1px solid rgba(15,23,42,0.08);box-shadow:inset 0 1px 0 rgba(255,255,255,0.9),0 8px 24px rgba(15,23,42,0.06);font-family:Geist,sans-serif;color:#0f172a"><div data-b-name="Brand" style="display:flex;align-items:center;gap:10px"><div style="width:24px;height:24px;border-radius:7px;background:#0f172a;display:flex;align-items:center;justify-content:center;color:#ffffff;font-size:12px;font-weight:600">K</div><span style="font-size:14px;font-weight:600;letter-spacing:-0.015em">Keyline</span></div><div data-b-name="Nav links" style="display:flex;align-items:center;gap:24px;font-size:13.5px;color:#475569"><span>Components</span><span>Tokens</span><span>Changelog</span><span>Docs</span></div><div data-b-name="Nav actions" style="display:flex;align-items:center;gap:8px"><button style="border:0;font-family:inherit;cursor:pointer;height:32px;padding:0 12px;border-radius:9px;background:transparent;color:#334155;font-size:13px;font-weight:500">Sign in</button><button style="border:0;font-family:inherit;cursor:pointer;height:32px;padding:0 14px;border-radius:9px;background:#0f172a;color:#ffffff;font-size:13px;font-weight:500">Get started</button></div></nav>"##,
        dark_html: r##"<nav data-b-name="Frost navbar" style="display:flex;align-items:center;justify-content:space-between;gap:24px;padding:12px 16px 12px 20px;border-radius:16px;background:rgba(20,22,28,0.76);backdrop-filter:blur(20px);border:1px solid rgba(255,255,255,0.1);box-shadow:inset 0 1px 0 rgba(255,255,255,0.12),0 12px 32px rgba(0,0,0,0.45);font-family:Geist,sans-serif;color:#f1f5f9"><div data-b-name="Brand" style="display:flex;align-items:center;gap:10px"><div style="width:24px;height:24px;border-radius:7px;background:#f8fafc;display:flex;align-items:center;justify-content:center;color:#0b0d12;font-size:12px;font-weight:600">K</div><span style="font-size:14px;font-weight:600;letter-spacing:-0.015em">Keyline</span></div><div data-b-name="Nav links" style="display:flex;align-items:center;gap:24px;font-size:13.5px;color:#94a3b8"><span>Components</span><span>Tokens</span><span>Changelog</span><span>Docs</span></div><div data-b-name="Nav actions" style="display:flex;align-items:center;gap:8px"><button style="border:0;font-family:inherit;cursor:pointer;height:32px;padding:0 12px;border-radius:9px;background:transparent;color:#cbd5e1;font-size:13px;font-weight:500">Sign in</button><button style="border:0;font-family:inherit;cursor:pointer;height:32px;padding:0 14px;border-radius:9px;background:#f8fafc;color:#0b0d12;font-size:13px;font-weight:500">Get started</button></div></nav>"##,
    },
    PatternDef {
        id: "frost-bento-card",
        kit_id: "keyline-frost",
        name: "Specular Keyline Card",
        category: "surfaces",
        summary: "Tactile frosted feature card with 1 px top rim highlight, pill badge, and tabular latency metric.",
        w: 420.0,
        h: 260.0,
        tags: &["card", "frost", "keyline", "bento", "metric"],
        light_html: r##"<article data-b-name="Keyline card" style="display:flex;flex-direction:column;justify-content:space-between;gap:20px;padding:24px;border-radius:20px;background:linear-gradient(180deg,#ffffff 0%,#f8fafc 100%);border:1px solid rgba(15,23,42,0.08);box-shadow:inset 0 1px 0 #ffffff,0 8px 24px rgba(15,23,42,0.05);font-family:Geist,sans-serif;color:#0f172a"><div style="display:flex;align-items:center;justify-content:space-between"><span style="padding:4px 10px;border-radius:999px;background:rgba(15,23,42,0.05);font-size:11.5px;font-weight:500;color:#475569;letter-spacing:0.01em">Local engine</span><span style="font-family:'Geist Mono',monospace;font-size:12px;font-variant-numeric:tabular-nums;color:#0f766e">1.9 ms p50</span></div><div style="display:flex;flex-direction:column;gap:8px"><h3 style="margin:0;font-size:20px;line-height:1.25;font-weight:600;letter-spacing:-0.02em;text-wrap:balance">Zero-latency local canvas</h3><p style="margin:0;font-size:14px;line-height:1.55;color:#475569">Every edit persists straight to SQLite with CRDT history and instant deterministic HTML output.</p></div></article>"##,
        dark_html: r##"<article data-b-name="Keyline card" style="display:flex;flex-direction:column;justify-content:space-between;gap:20px;padding:24px;border-radius:20px;background:linear-gradient(180deg,#171920 0%,#111318 100%);border:1px solid rgba(255,255,255,0.09);box-shadow:inset 0 1px 0 rgba(255,255,255,0.12);font-family:Geist,sans-serif;color:#f1f5f9"><div style="display:flex;align-items:center;justify-content:space-between"><span style="padding:4px 10px;border-radius:999px;background:rgba(255,255,255,0.07);font-size:11.5px;font-weight:500;color:#cbd5e1;letter-spacing:0.01em">Local engine</span><span style="font-family:'Geist Mono',monospace;font-size:12px;font-variant-numeric:tabular-nums;color:#34d399">1.9 ms p50</span></div><div style="display:flex;flex-direction:column;gap:8px"><h3 style="margin:0;font-size:20px;line-height:1.25;font-weight:600;letter-spacing:-0.02em;text-wrap:balance">Zero-latency local canvas</h3><p style="margin:0;font-size:14px;line-height:1.55;color:#94a3b8">Every edit persists straight to SQLite with CRDT history and instant deterministic HTML output.</p></div></article>"##,
    },
    PatternDef {
        id: "hig-grouped-sheet",
        kit_id: "apple-hig",
        name: "HIG Concentric Settings Sheet",
        category: "interaction",
        summary: "Apple HIG grouped preferences sheet with concentric radii (18 px outer / 12 px inner), tactile rows, and spring spec.",
        w: 440.0,
        h: 340.0,
        tags: &["hig", "apple", "settings", "sheet", "list", "concentric"],
        light_html: r##"<section data-b-name="HIG Sheet" style="display:flex;flex-direction:column;gap:14px;padding:18px;border-radius:20px;background:#f5f5f7;border:1px solid rgba(0,0,0,0.08);font-family:Inter,sans-serif;color:#1d1d1f"><div style="display:flex;align-items:baseline;justify-content:space-between;padding:0 4px"><h2 style="margin:0;font-size:17px;font-weight:600;letter-spacing:-0.015em">Display &amp; Motion</h2><span style="font-size:12px;color:#6e6e73">Spring 420 / 32</span></div><div data-b-name="Grouped list" style="display:flex;flex-direction:column;border-radius:14px;background:#ffffff;border:1px solid rgba(0,0,0,0.06);overflow:hidden"><div style="display:flex;align-items:center;justify-content:space-between;padding:13px 16px;border-bottom:1px solid rgba(0,0,0,0.06)"><div><div style="font-size:14px;font-weight:500">Adaptive refresh</div><div style="font-size:12px;color:#6e6e73;margin-top:2px">Matches 120 Hz canvas gestures</div></div><div style="width:42px;height:24px;border-radius:999px;background:#0071e3;padding:2px;display:flex;justify-content:flex-end;align-items:center"><div style="width:20px;height:20px;border-radius:999px;background:#ffffff"></div></div></div><div style="display:flex;align-items:center;justify-content:space-between;padding:13px 16px;border-bottom:1px solid rgba(0,0,0,0.06)"><div><div style="font-size:14px;font-weight:500">Concentric corners</div><div style="font-size:12px;color:#6e6e73;margin-top:2px">Inner radius = outer minus inset</div></div><span style="font-size:13px;color:#6e6e73">Automatic</span></div><div style="display:flex;align-items:center;justify-content:space-between;padding:13px 16px"><div><div style="font-size:14px;font-weight:500">Reduce motion</div><div style="font-size:12px;color:#6e6e73;margin-top:2px">Cross-fade transitions only</div></div><span style="font-size:13px;color:#6e6e73">Off</span></div></div></section>"##,
        dark_html: r##"<section data-b-name="HIG Sheet" style="display:flex;flex-direction:column;gap:14px;padding:18px;border-radius:20px;background:#161618;border:1px solid rgba(255,255,255,0.09);font-family:Inter,sans-serif;color:#f5f5f7"><div style="display:flex;align-items:baseline;justify-content:space-between;padding:0 4px"><h2 style="margin:0;font-size:17px;font-weight:600;letter-spacing:-0.015em">Display &amp; Motion</h2><span style="font-size:12px;color:#8e8e93">Spring 420 / 32</span></div><div data-b-name="Grouped list" style="display:flex;flex-direction:column;border-radius:14px;background:#202024;border:1px solid rgba(255,255,255,0.07);overflow:hidden"><div style="display:flex;align-items:center;justify-content:space-between;padding:13px 16px;border-bottom:1px solid rgba(255,255,255,0.07)"><div><div style="font-size:14px;font-weight:500">Adaptive refresh</div><div style="font-size:12px;color:#a1a1a6;margin-top:2px">Matches 120 Hz canvas gestures</div></div><div style="width:42px;height:24px;border-radius:999px;background:#0a84ff;padding:2px;display:flex;justify-content:flex-end;align-items:center"><div style="width:20px;height:20px;border-radius:999px;background:#ffffff"></div></div></div><div style="display:flex;align-items:center;justify-content:space-between;padding:13px 16px;border-bottom:1px solid rgba(255,255,255,0.07)"><div><div style="font-size:14px;font-weight:500">Concentric corners</div><div style="font-size:12px;color:#a1a1a6;margin-top:2px">Inner radius = outer minus inset</div></div><span style="font-size:13px;color:#a1a1a6">Automatic</span></div><div style="display:flex;align-items:center;justify-content:space-between;padding:13px 16px"><div><div style="font-size:14px;font-weight:500">Reduce motion</div><div style="font-size:12px;color:#a1a1a6;margin-top:2px">Cross-fade transitions only</div></div><span style="font-size:13px;color:#a1a1a6">Off</span></div></div></section>"##,
    },
    PatternDef {
        id: "hig-action-pill",
        kit_id: "apple-hig",
        name: "Floating Action Pill",
        category: "interaction",
        summary: "Compact segmented pill toolbar with active highlight thumb and optical padding.",
        w: 360.0,
        h: 56.0,
        tags: &["pill", "toolbar", "segmented", "hig", "motion"],
        light_html: r##"<div data-b-name="Action pill" style="display:inline-flex;align-items:center;gap:4px;padding:5px;border-radius:999px;background:#ffffff;border:1px solid rgba(15,23,42,0.09);box-shadow:0 6px 20px rgba(15,23,42,0.08);font-family:Geist,sans-serif"><button style="border:0;font-family:inherit;cursor:pointer;height:34px;padding:0 16px;border-radius:999px;background:#111315;color:#ffffff;font-size:13px;font-weight:500">Design</button><button style="border:0;font-family:inherit;cursor:pointer;height:34px;padding:0 16px;border-radius:999px;background:transparent;color:#475569;font-size:13px;font-weight:500">Prototype</button><button style="border:0;font-family:inherit;cursor:pointer;height:34px;padding:0 16px;border-radius:999px;background:transparent;color:#475569;font-size:13px;font-weight:500">Inspect</button></div>"##,
        dark_html: r##"<div data-b-name="Action pill" style="display:inline-flex;align-items:center;gap:4px;padding:5px;border-radius:999px;background:#18191d;border:1px solid rgba(255,255,255,0.1);box-shadow:inset 0 1px 0 rgba(255,255,255,0.1),0 10px 28px rgba(0,0,0,0.45);font-family:Geist,sans-serif"><button style="border:0;font-family:inherit;cursor:pointer;height:34px;padding:0 16px;border-radius:999px;background:#f4f4f5;color:#09090b;font-size:13px;font-weight:500">Design</button><button style="border:0;font-family:inherit;cursor:pointer;height:34px;padding:0 16px;border-radius:999px;background:transparent;color:#a1a1aa;font-size:13px;font-weight:500">Prototype</button><button style="border:0;font-family:inherit;cursor:pointer;height:34px;padding:0 16px;border-radius:999px;background:transparent;color:#a1a1aa;font-size:13px;font-weight:500">Inspect</button></div>"##,
    },
    PatternDef {
        id: "shadcn-command-dialog",
        kit_id: "shadcn-ui-sdk",
        name: "Command Palette Dialog",
        category: "components",
        summary: "Accessible shadcn/ui & ui-sdk command palette with search input, active row, and shortcut keycaps.",
        w: 480.0,
        h: 320.0,
        tags: &["command", "palette", "shadcn", "dialog", "search", "keyboard"],
        light_html: r##"<div data-b-name="Command palette" style="display:flex;flex-direction:column;border-radius:14px;background:#ffffff;border:1px solid #e4e4e7;box-shadow:0 16px 40px rgba(9,9,11,0.12);overflow:hidden;font-family:Geist,sans-serif;color:#09090b"><div style="display:flex;align-items:center;gap:10px;padding:12px 16px;border-bottom:1px solid #f4f4f5"><span style="font-size:14px;color:#71717a">Search commands or jump to a frame…</span></div><div style="display:flex;flex-direction:column;gap:2px;padding:8px"><div style="padding:6px 10px;font-size:11px;font-weight:500;color:#71717a;letter-spacing:0.02em">Canvas actions</div><div style="display:flex;align-items:center;justify-content:space-between;padding:9px 10px;border-radius:8px;background:#f4f4f5"><span style="font-size:13.5px;font-weight:500">New responsive frame</span><span style="font-family:'Geist Mono',monospace;font-size:11px;padding:2px 6px;border-radius:5px;background:#ffffff;border:1px solid #e4e4e7;color:#52525b">F</span></div><div style="display:flex;align-items:center;justify-content:space-between;padding:9px 10px;border-radius:8px"><span style="font-size:13.5px;color:#3f3f46">Grab element for coding agent</span><span style="font-family:'Geist Mono',monospace;font-size:11px;padding:2px 6px;border-radius:5px;background:#fafafa;border:1px solid #e4e4e7;color:#71717a">Ctrl Shift G</span></div><div style="display:flex;align-items:center;justify-content:space-between;padding:9px 10px;border-radius:8px"><span style="font-size:13.5px;color:#3f3f46">Open live browser mirror</span><span style="font-family:'Geist Mono',monospace;font-size:11px;padding:2px 6px;border-radius:5px;background:#fafafa;border:1px solid #e4e4e7;color:#71717a">Shift Space</span></div></div></div>"##,
        dark_html: r##"<div data-b-name="Command palette" style="display:flex;flex-direction:column;border-radius:14px;background:#111113;border:1px solid rgba(255,255,255,0.1);box-shadow:0 20px 50px rgba(0,0,0,0.6);overflow:hidden;font-family:Geist,sans-serif;color:#fafafa"><div style="display:flex;align-items:center;gap:10px;padding:12px 16px;border-bottom:1px solid rgba(255,255,255,0.08)"><span style="font-size:14px;color:#71717a">Search commands or jump to a frame…</span></div><div style="display:flex;flex-direction:column;gap:2px;padding:8px"><div style="padding:6px 10px;font-size:11px;font-weight:500;color:#71717a;letter-spacing:0.02em">Canvas actions</div><div style="display:flex;align-items:center;justify-content:space-between;padding:9px 10px;border-radius:8px;background:#1f1f24"><span style="font-size:13.5px;font-weight:500">New responsive frame</span><span style="font-family:'Geist Mono',monospace;font-size:11px;padding:2px 6px;border-radius:5px;background:#111113;border:1px solid rgba(255,255,255,0.12);color:#d4d4d8">F</span></div><div style="display:flex;align-items:center;justify-content:space-between;padding:9px 10px;border-radius:8px"><span style="font-size:13.5px;color:#d4d4d8">Grab element for coding agent</span><span style="font-family:'Geist Mono',monospace;font-size:11px;padding:2px 6px;border-radius:5px;background:#18181b;border:1px solid rgba(255,255,255,0.1);color:#a1a1aa">Ctrl Shift G</span></div><div style="display:flex;align-items:center;justify-content:space-between;padding:9px 10px;border-radius:8px"><span style="font-size:13.5px;color:#d4d4d8">Open live browser mirror</span><span style="font-family:'Geist Mono',monospace;font-size:11px;padding:2px 6px;border-radius:5px;background:#18181b;border:1px solid rgba(255,255,255,0.1);color:#a1a1aa">Shift Space</span></div></div></div>"##,
    },
    PatternDef {
        id: "heroui-pricing-tier",
        kit_id: "shadcn-ui-sdk",
        name: "HeroUI Pricing Tier",
        category: "components",
        summary: "Clean SaaS pricing card with tabular price row, checkmark feature list, and full-width primary action.",
        w: 360.0,
        h: 400.0,
        tags: &["pricing", "heroui", "shadcn", "card", "saas"],
        light_html: r##"<article data-b-name="Pricing tier" style="display:flex;flex-direction:column;gap:20px;padding:26px;border-radius:20px;background:#ffffff;border:1px solid rgba(15,23,42,0.1);box-shadow:0 12px 32px rgba(15,23,42,0.06);font-family:Geist,sans-serif;color:#0f172a"><div style="display:flex;align-items:center;justify-content:space-between"><span style="font-size:15px;font-weight:600">Studio</span><span style="padding:3px 9px;border-radius:999px;background:#eff6ff;color:#1d4ed8;font-size:11.5px;font-weight:500">Popular</span></div><div style="display:flex;align-items:baseline;gap:6px"><span style="font-size:40px;line-height:1;font-weight:600;letter-spacing:-0.03em;font-variant-numeric:tabular-nums">$24</span><span style="font-size:13.5px;color:#64748b">per seat / month</span></div><p style="margin:0;font-size:13.5px;line-height:1.5;color:#475569">For product design teams shipping directly with local coding agents.</p><ul style="margin:0;padding:0;list-style:none;display:flex;flex-direction:column;gap:10px;font-size:13.5px;color:#334155"><li>Unlimited local .beryl projects</li><li>Real-time MCP &amp; ACP canvas bridge</li><li>Version history &amp; design lint</li><li>Static HTML, SVG &amp; PNG exports</li></ul><button style="border:0;font-family:inherit;cursor:pointer;margin-top:auto;height:40px;border-radius:10px;background:#0f172a;color:#ffffff;font-size:14px;font-weight:500">Start 14-day trial</button></article>"##,
        dark_html: r##"<article data-b-name="Pricing tier" style="display:flex;flex-direction:column;gap:20px;padding:26px;border-radius:20px;background:#14161b;border:1px solid rgba(255,255,255,0.11);box-shadow:inset 0 1px 0 rgba(255,255,255,0.1);font-family:Geist,sans-serif;color:#f8fafc"><div style="display:flex;align-items:center;justify-content:space-between"><span style="font-size:15px;font-weight:600">Studio</span><span style="padding:3px 9px;border-radius:999px;background:rgba(59,130,246,0.18);color:#93c5fd;font-size:11.5px;font-weight:500">Popular</span></div><div style="display:flex;align-items:baseline;gap:6px"><span style="font-size:40px;line-height:1;font-weight:600;letter-spacing:-0.03em;font-variant-numeric:tabular-nums">$24</span><span style="font-size:13.5px;color:#94a3b8">per seat / month</span></div><p style="margin:0;font-size:13.5px;line-height:1.5;color:#cbd5e1">For product design teams shipping directly with local coding agents.</p><ul style="margin:0;padding:0;list-style:none;display:flex;flex-direction:column;gap:10px;font-size:13.5px;color:#cbd5e1"><li>Unlimited local .beryl projects</li><li>Real-time MCP &amp; ACP canvas bridge</li><li>Version history &amp; design lint</li><li>Static HTML, SVG &amp; PNG exports</li></ul><button style="border:0;font-family:inherit;cursor:pointer;margin-top:auto;height:40px;border-radius:10px;background:#f8fafc;color:#0b0d12;font-size:14px;font-weight:500">Start 14-day trial</button></article>"##,
    },
    PatternDef {
        id: "openui-kpi-strip",
        kit_id: "openui-dashboards",
        name: "OpenDashboards KPI Strip",
        category: "data",
        summary: "Three-column KPI metric strip with tabular numerals, trend deltas, and crisp inline SVG sparklines.",
        w: 920.0,
        h: 168.0,
        tags: &["kpi", "dashboard", "openui", "metrics", "sparkline", "stats"],
        light_html: r##"<section data-b-name="KPI strip" style="display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:16px;font-family:Geist,sans-serif;color:#0f172a"><div data-b-name="KPI Revenue" style="display:flex;flex-direction:column;gap:12px;padding:20px;border-radius:14px;background:#ffffff;border:1px solid rgba(15,23,42,0.08)"><div style="display:flex;justify-content:space-between;align-items:center"><span style="font-size:12.5px;font-weight:500;color:#64748b">Net revenue</span><span style="font-size:12px;font-weight:500;color:#047857;font-variant-numeric:tabular-nums">+14.2%</span></div><div style="display:flex;align-items:flex-end;justify-content:space-between;gap:12px"><span style="font-size:28px;line-height:1;font-weight:600;letter-spacing:-0.025em;font-variant-numeric:tabular-nums">$128,450</span><svg width="88" height="28" viewBox="0 0 88 28" fill="none"><path d="M2 24L18 19L34 21L50 12L66 14L86 4" stroke="#059669" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg></div><span style="font-size:11.5px;color:#64748b">vs $112,480 prior 30 days</span></div><div data-b-name="KPI Active" style="display:flex;flex-direction:column;gap:12px;padding:20px;border-radius:14px;background:#ffffff;border:1px solid rgba(15,23,42,0.08)"><div style="display:flex;justify-content:space-between;align-items:center"><span style="font-size:12.5px;font-weight:500;color:#64748b">Active workspaces</span><span style="font-size:12px;font-weight:500;color:#047857;font-variant-numeric:tabular-nums">+8.6%</span></div><div style="display:flex;align-items:flex-end;justify-content:space-between;gap:12px"><span style="font-size:28px;line-height:1;font-weight:600;letter-spacing:-0.025em;font-variant-numeric:tabular-nums">4,812</span><svg width="88" height="28" viewBox="0 0 88 28" fill="none"><path d="M2 22L20 18L36 16L54 14L70 9L86 6" stroke="#2563eb" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg></div><span style="font-size:11.5px;color:#64748b">94.1% weekly retention</span></div><div data-b-name="KPI Latency" style="display:flex;flex-direction:column;gap:12px;padding:20px;border-radius:14px;background:#ffffff;border:1px solid rgba(15,23,42,0.08)"><div style="display:flex;justify-content:space-between;align-items:center"><span style="font-size:12.5px;font-weight:500;color:#64748b">P95 response</span><span style="font-size:12px;font-weight:500;color:#047857;font-variant-numeric:tabular-nums">-18 ms</span></div><div style="display:flex;align-items:flex-end;justify-content:space-between;gap:12px"><span style="font-size:28px;line-height:1;font-weight:600;letter-spacing:-0.025em;font-variant-numeric:tabular-nums">42 ms</span><svg width="88" height="28" viewBox="0 0 88 28" fill="none"><path d="M2 6L18 11L36 13L52 18L70 20L86 23" stroke="#0f172a" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg></div><span style="font-size:11.5px;color:#64748b">Across 12 edge regions</span></div></section>"##,
        dark_html: r##"<section data-b-name="KPI strip" style="display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:16px;font-family:Geist,sans-serif;color:#f8fafc"><div data-b-name="KPI Revenue" style="display:flex;flex-direction:column;gap:12px;padding:20px;border-radius:14px;background:#14161b;border:1px solid rgba(255,255,255,0.08)"><div style="display:flex;justify-content:space-between;align-items:center"><span style="font-size:12.5px;font-weight:500;color:#94a3b8">Net revenue</span><span style="font-size:12px;font-weight:500;color:#34d399;font-variant-numeric:tabular-nums">+14.2%</span></div><div style="display:flex;align-items:flex-end;justify-content:space-between;gap:12px"><span style="font-size:28px;line-height:1;font-weight:600;letter-spacing:-0.025em;font-variant-numeric:tabular-nums">$128,450</span><svg width="88" height="28" viewBox="0 0 88 28" fill="none"><path d="M2 24L18 19L34 21L50 12L66 14L86 4" stroke="#34d399" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg></div><span style="font-size:11.5px;color:#94a3b8">vs $112,480 prior 30 days</span></div><div data-b-name="KPI Active" style="display:flex;flex-direction:column;gap:12px;padding:20px;border-radius:14px;background:#14161b;border:1px solid rgba(255,255,255,0.08)"><div style="display:flex;justify-content:space-between;align-items:center"><span style="font-size:12.5px;font-weight:500;color:#94a3b8">Active workspaces</span><span style="font-size:12px;font-weight:500;color:#34d399;font-variant-numeric:tabular-nums">+8.6%</span></div><div style="display:flex;align-items:flex-end;justify-content:space-between;gap:12px"><span style="font-size:28px;line-height:1;font-weight:600;letter-spacing:-0.025em;font-variant-numeric:tabular-nums">4,812</span><svg width="88" height="28" viewBox="0 0 88 28" fill="none"><path d="M2 22L20 18L36 16L54 14L70 9L86 6" stroke="#60a5fa" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg></div><span style="font-size:11.5px;color:#94a3b8">94.1% weekly retention</span></div><div data-b-name="KPI Latency" style="display:flex;flex-direction:column;gap:12px;padding:20px;border-radius:14px;background:#14161b;border:1px solid rgba(255,255,255,0.08)"><div style="display:flex;justify-content:space-between;align-items:center"><span style="font-size:12.5px;font-weight:500;color:#94a3b8">P95 response</span><span style="font-size:12px;font-weight:500;color:#34d399;font-variant-numeric:tabular-nums">-18 ms</span></div><div style="display:flex;align-items:flex-end;justify-content:space-between;gap:12px"><span style="font-size:28px;line-height:1;font-weight:600;letter-spacing:-0.025em;font-variant-numeric:tabular-nums">42 ms</span><svg width="88" height="28" viewBox="0 0 88 28" fill="none"><path d="M2 6L18 11L36 13L52 18L70 20L86 23" stroke="#e2e8f0" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg></div><span style="font-size:11.5px;color:#94a3b8">Across 12 edge regions</span></div></section>"##,
    },
    PatternDef {
        id: "openui-area-chart-card",
        kit_id: "openui-dashboards",
        name: "Analytics Area Chart Card",
        category: "data",
        summary: "Clean SVG area chart card with horizontal gridlines, date axis, and timeframe pills.",
        w: 680.0,
        h: 320.0,
        tags: &["chart", "area", "graph", "openui", "dashboard", "svg"],
        light_html: r##"<section data-b-name="Area chart card" style="display:flex;flex-direction:column;gap:16px;padding:22px 24px;border-radius:16px;background:#ffffff;border:1px solid rgba(15,23,42,0.08);font-family:Geist,sans-serif;color:#0f172a"><div style="display:flex;align-items:flex-start;justify-content:space-between;gap:16px"><div><h3 style="margin:0;font-size:15px;font-weight:600">Design commits per day</h3><p style="margin:4px 0 0;font-size:12.5px;color:#64748b">Human + agent edits merged across active pages</p></div><div style="display:flex;gap:4px;padding:3px;border-radius:8px;background:#f1f5f9;font-size:12px"><span style="padding:4px 9px;border-radius:6px;background:#ffffff;font-weight:500;color:#0f172a">30D</span><span style="padding:4px 9px;color:#64748b">90D</span><span style="padding:4px 9px;color:#64748b">1Y</span></div></div><svg viewBox="0 0 600 180" style="width:100%;height:180px;display:block" fill="none"><line x1="0" y1="36" x2="600" y2="36" stroke="#e2e8f0" stroke-dasharray="3 4"/><line x1="0" y1="90" x2="600" y2="90" stroke="#e2e8f0" stroke-dasharray="3 4"/><line x1="0" y1="144" x2="600" y2="144" stroke="#e2e8f0"/><path d="M0 140 L75 124 L150 130 L225 96 L300 104 L375 68 L450 76 L525 44 L600 32 L600 176 L0 176 Z" fill="rgba(37,99,235,0.10)"/><path d="M0 140 L75 124 L150 130 L225 96 L300 104 L375 68 L450 76 L525 44 L600 32" stroke="#2563eb" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"/></svg><div style="display:flex;justify-content:space-between;font-family:'Geist Mono',monospace;font-size:11px;color:#64748b;font-variant-numeric:tabular-nums"><span>Nov 8</span><span>Nov 15</span><span>Nov 22</span><span>Nov 29</span><span>Dec 7</span></div></section>"##,
        dark_html: r##"<section data-b-name="Area chart card" style="display:flex;flex-direction:column;gap:16px;padding:22px 24px;border-radius:16px;background:#14161b;border:1px solid rgba(255,255,255,0.08);font-family:Geist,sans-serif;color:#f8fafc"><div style="display:flex;align-items:flex-start;justify-content:space-between;gap:16px"><div><h3 style="margin:0;font-size:15px;font-weight:600">Design commits per day</h3><p style="margin:4px 0 0;font-size:12.5px;color:#94a3b8">Human + agent edits merged across active pages</p></div><div style="display:flex;gap:4px;padding:3px;border-radius:8px;background:#1e2028;font-size:12px"><span style="padding:4px 9px;border-radius:6px;background:#2b2e38;font-weight:500;color:#f8fafc">30D</span><span style="padding:4px 9px;color:#94a3b8">90D</span><span style="padding:4px 9px;color:#94a3b8">1Y</span></div></div><svg viewBox="0 0 600 180" style="width:100%;height:180px;display:block" fill="none"><line x1="0" y1="36" x2="600" y2="36" stroke="rgba(255,255,255,0.08)" stroke-dasharray="3 4"/><line x1="0" y1="90" x2="600" y2="90" stroke="rgba(255,255,255,0.08)" stroke-dasharray="3 4"/><line x1="0" y1="144" x2="600" y2="144" stroke="rgba(255,255,255,0.08)"/><path d="M0 140 L75 124 L150 130 L225 96 L300 104 L375 68 L450 76 L525 44 L600 32 L600 176 L0 176 Z" fill="rgba(96,165,250,0.16)"/><path d="M0 140 L75 124 L150 130 L225 96 L300 104 L375 68 L450 76 L525 44 L600 32" stroke="#60a5fa" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"/></svg><div style="display:flex;justify-content:space-between;font-family:'Geist Mono',monospace;font-size:11px;color:#94a3b8;font-variant-numeric:tabular-nums"><span>Nov 8</span><span>Nov 15</span><span>Nov 22</span><span>Nov 29</span><span>Dec 7</span></div></section>"##,
    },
    PatternDef {
        id: "openui-data-table",
        kit_id: "openui-dashboards",
        name: "Operational Data Table",
        category: "data",
        summary: "Scannable data table with status indicators, monospace IDs, and right-aligned tabular figures.",
        w: 760.0,
        h: 280.0,
        tags: &["table", "data", "dashboard", "openui", "list"],
        light_html: r##"<section data-b-name="Data table" style="border-radius:14px;background:#ffffff;border:1px solid rgba(15,23,42,0.08);overflow:hidden;font-family:Geist,sans-serif;color:#0f172a"><table style="width:100%;font-size:13px"><thead><tr style="border-bottom:1px solid rgba(15,23,42,0.08);background:#f8fafc;text-align:left;color:#64748b"><th style="padding:11px 16px;font-weight:500">Frame</th><th style="padding:11px 16px;font-weight:500">Status</th><th style="padding:11px 16px;font-weight:500">Agent</th><th style="padding:11px 16px;font-weight:500;text-align:right">Layers</th><th style="padding:11px 16px;font-weight:500;text-align:right">Contrast</th></tr></thead><tbody><tr style="border-bottom:1px solid rgba(15,23,42,0.06)"><td style="padding:12px 16px;font-weight:500">Checkout Flow</td><td style="padding:12px 16px;color:#047857">Approved</td><td style="padding:12px 16px;color:#475569">Claude Code</td><td style="padding:12px 16px;text-align:right;font-variant-numeric:tabular-nums">84</td><td style="padding:12px 16px;text-align:right;font-family:'Geist Mono',monospace;font-variant-numeric:tabular-nums">7.4:1</td></tr><tr style="border-bottom:1px solid rgba(15,23,42,0.06)"><td style="padding:12px 16px;font-weight:500">Analytics Overview</td><td style="padding:12px 16px;color:#1d4ed8">In review</td><td style="padding:12px 16px;color:#475569">Codex</td><td style="padding:12px 16px;text-align:right;font-variant-numeric:tabular-nums">142</td><td style="padding:12px 16px;text-align:right;font-family:'Geist Mono',monospace;font-variant-numeric:tabular-nums">6.1:1</td></tr><tr><td style="padding:12px 16px;font-weight:500">Mobile Onboarding</td><td style="padding:12px 16px;color:#047857">Approved</td><td style="padding:12px 16px;color:#475569">OpenCode</td><td style="padding:12px 16px;text-align:right;font-variant-numeric:tabular-nums">56</td><td style="padding:12px 16px;text-align:right;font-family:'Geist Mono',monospace;font-variant-numeric:tabular-nums">8.2:1</td></tr></tbody></table></section>"##,
        dark_html: r##"<section data-b-name="Data table" style="border-radius:14px;background:#14161b;border:1px solid rgba(255,255,255,0.08);overflow:hidden;font-family:Geist,sans-serif;color:#f8fafc"><table style="width:100%;font-size:13px"><thead><tr style="border-bottom:1px solid rgba(255,255,255,0.08);background:#1a1d24;text-align:left;color:#94a3b8"><th style="padding:11px 16px;font-weight:500">Frame</th><th style="padding:11px 16px;font-weight:500">Status</th><th style="padding:11px 16px;font-weight:500">Agent</th><th style="padding:11px 16px;font-weight:500;text-align:right">Layers</th><th style="padding:11px 16px;font-weight:500;text-align:right">Contrast</th></tr></thead><tbody><tr style="border-bottom:1px solid rgba(255,255,255,0.06)"><td style="padding:12px 16px;font-weight:500">Checkout Flow</td><td style="padding:12px 16px;color:#34d399">Approved</td><td style="padding:12px 16px;color:#cbd5e1">Claude Code</td><td style="padding:12px 16px;text-align:right;font-variant-numeric:tabular-nums">84</td><td style="padding:12px 16px;text-align:right;font-family:'Geist Mono',monospace;font-variant-numeric:tabular-nums">7.4:1</td></tr><tr style="border-bottom:1px solid rgba(255,255,255,0.06)"><td style="padding:12px 16px;font-weight:500">Analytics Overview</td><td style="padding:12px 16px;color:#60a5fa">In review</td><td style="padding:12px 16px;color:#cbd5e1">Codex</td><td style="padding:12px 16px;text-align:right;font-variant-numeric:tabular-nums">142</td><td style="padding:12px 16px;text-align:right;font-family:'Geist Mono',monospace;font-variant-numeric:tabular-nums">6.1:1</td></tr><tr><td style="padding:12px 16px;font-weight:500">Mobile Onboarding</td><td style="padding:12px 16px;color:#34d399">Approved</td><td style="padding:12px 16px;color:#cbd5e1">OpenCode</td><td style="padding:12px 16px;text-align:right;font-variant-numeric:tabular-nums">56</td><td style="padding:12px 16px;text-align:right;font-family:'Geist Mono',monospace;font-variant-numeric:tabular-nums">8.2:1</td></tr></tbody></table></section>"##,
    },
    PatternDef {
        id: "aicanvas-editorial-hero",
        kit_id: "aicanvas-blocks",
        name: "Editorial SaaS Hero",
        category: "marketing",
        summary: "Left-aligned editorial hero pairing Hedvig Letters Serif headline with Geist body and crisp dual CTAs.",
        w: 1120.0,
        h: 460.0,
        tags: &["hero", "landing", "editorial", "aicanvas", "marketing"],
        light_html: r##"<section data-b-name="Editorial hero" style="display:flex;flex-direction:column;justify-content:center;gap:24px;padding:64px 72px;border-radius:24px;background:#faf9f6;border:1px solid rgba(17,19,21,0.08);font-family:Geist,sans-serif;color:#111315"><span style="align-self:flex-start;padding:5px 12px;border-radius:999px;background:#ffffff;border:1px solid rgba(17,19,21,0.1);font-size:12px;font-weight:500;color:#4b5563">Local-first design canvas · v0.1</span><h1 style="margin:0;max-width:16ch;font-family:'Hedvig Letters Serif',serif;font-size:56px;line-height:1.04;font-weight:400;letter-spacing:-0.025em;text-wrap:balance">Design side by side with your coding agents.</h1><p style="margin:0;max-width:52ch;font-size:17px;line-height:1.6;color:#4b5563">Frames hold real HTML and CSS. Inspect computed styles, grab any element into an agent prompt, and mirror live in the browser.</p><div style="display:flex;align-items:center;gap:12px;margin-top:4px"><button style="border:0;font-family:inherit;cursor:pointer;height:42px;padding:0 20px;border-radius:10px;background:#111315;color:#ffffff;font-size:14px;font-weight:500">Create a project</button><button style="font-family:inherit;cursor:pointer;height:42px;padding:0 18px;border-radius:10px;background:#ffffff;border:1px solid rgba(17,19,21,0.12);color:#111315;font-size:14px;font-weight:500">Read the guide</button></div></section>"##,
        dark_html: r##"<section data-b-name="Editorial hero" style="display:flex;flex-direction:column;justify-content:center;gap:24px;padding:64px 72px;border-radius:24px;background:#0e1014;border:1px solid rgba(255,255,255,0.09);font-family:Geist,sans-serif;color:#f4f4f5"><span style="align-self:flex-start;padding:5px 12px;border-radius:999px;background:#171920;border:1px solid rgba(255,255,255,0.1);font-size:12px;font-weight:500;color:#a1a1aa">Local-first design canvas · v0.1</span><h1 style="margin:0;max-width:16ch;font-family:'Hedvig Letters Serif',serif;font-size:56px;line-height:1.04;font-weight:400;letter-spacing:-0.025em;text-wrap:balance">Design side by side with your coding agents.</h1><p style="margin:0;max-width:52ch;font-size:17px;line-height:1.6;color:#a1a1aa">Frames hold real HTML and CSS. Inspect computed styles, grab any element into an agent prompt, and mirror live in the browser.</p><div style="display:flex;align-items:center;gap:12px;margin-top:4px"><button style="border:0;font-family:inherit;cursor:pointer;height:42px;padding:0 20px;border-radius:10px;background:#f4f4f5;color:#09090b;font-size:14px;font-weight:500">Create a project</button><button style="font-family:inherit;cursor:pointer;height:42px;padding:0 18px;border-radius:10px;background:#171920;border:1px solid rgba(255,255,255,0.12);color:#f4f4f5;font-size:14px;font-weight:500">Read the guide</button></div></section>"##,
    },
    PatternDef {
        id: "aicanvas-bento-grid",
        kit_id: "aicanvas-blocks",
        name: "Asymmetric Bento Showcase",
        category: "marketing",
        summary: "Asymmetric 7/5 bento feature grid with clear focal hierarchy and zero clutter.",
        w: 980.0,
        h: 340.0,
        tags: &["bento", "grid", "features", "aicanvas", "layout"],
        light_html: r##"<section data-b-name="Bento grid" style="display:grid;grid-template-columns:7fr 5fr;gap:16px;font-family:Geist,sans-serif;color:#0f172a"><article data-b-name="Lead bento" style="display:flex;flex-direction:column;justify-content:space-between;padding:28px;border-radius:20px;background:#f4f6f8;border:1px solid rgba(15,23,42,0.08)"><div><span style="font-size:12px;font-weight:500;color:#475569">01 · Real HTML &amp; CSS</span><h3 style="margin:10px 0 8px;font-size:24px;line-height:1.2;font-weight:600;letter-spacing:-0.02em">What you see is what ships</h3><p style="margin:0;max-width:40ch;font-size:14px;line-height:1.55;color:#475569">No translation layer between mockups and code. Every token, grid and flex track renders in WebView2.</p></div><div style="display:flex;gap:8px;margin-top:24px"><span style="padding:6px 10px;border-radius:8px;background:#ffffff;border:1px solid rgba(15,23,42,0.08);font-family:'Geist Mono',monospace;font-size:11.5px">display: grid</span><span style="padding:6px 10px;border-radius:8px;background:#ffffff;border:1px solid rgba(15,23,42,0.08);font-family:'Geist Mono',monospace;font-size:11.5px">gap: 16px</span></div></article><div style="display:flex;flex-direction:column;gap:16px"><article data-b-name="Secondary bento A" style="flex:1;padding:22px;border-radius:20px;background:#ffffff;border:1px solid rgba(15,23,42,0.08)"><h4 style="margin:0 0 6px;font-size:16px;font-weight:600">Design lint built in</h4><p style="margin:0;font-size:13.5px;line-height:1.5;color:#475569">Catches contrast, touch targets and spacing drift before handoff.</p></article><article data-b-name="Secondary bento B" style="flex:1;padding:22px;border-radius:20px;background:#111315;color:#f8fafc"><h4 style="margin:0 0 6px;font-size:16px;font-weight:600">Works offline</h4><p style="margin:0;font-size:13.5px;line-height:1.5;color:#94a3b8">9,500+ bundled icons, OFL typefaces, and zero cloud rendering.</p></article></div></section>"##,
        dark_html: r##"<section data-b-name="Bento grid" style="display:grid;grid-template-columns:7fr 5fr;gap:16px;font-family:Geist,sans-serif;color:#f8fafc"><article data-b-name="Lead bento" style="display:flex;flex-direction:column;justify-content:space-between;padding:28px;border-radius:20px;background:#161920;border:1px solid rgba(255,255,255,0.09)"><div><span style="font-size:12px;font-weight:500;color:#94a3b8">01 · Real HTML &amp; CSS</span><h3 style="margin:10px 0 8px;font-size:24px;line-height:1.2;font-weight:600;letter-spacing:-0.02em">What you see is what ships</h3><p style="margin:0;max-width:40ch;font-size:14px;line-height:1.55;color:#94a3b8">No translation layer between mockups and code. Every token, grid and flex track renders in WebView2.</p></div><div style="display:flex;gap:8px;margin-top:24px"><span style="padding:6px 10px;border-radius:8px;background:#0e1014;border:1px solid rgba(255,255,255,0.09);font-family:'Geist Mono',monospace;font-size:11.5px;color:#cbd5e1">display: grid</span><span style="padding:6px 10px;border-radius:8px;background:#0e1014;border:1px solid rgba(255,255,255,0.09);font-family:'Geist Mono',monospace;font-size:11.5px;color:#cbd5e1">gap: 16px</span></div></article><div style="display:flex;flex-direction:column;gap:16px"><article data-b-name="Secondary bento A" style="flex:1;padding:22px;border-radius:20px;background:#12141a;border:1px solid rgba(255,255,255,0.08)"><h4 style="margin:0 0 6px;font-size:16px;font-weight:600">Design lint built in</h4><p style="margin:0;font-size:13.5px;line-height:1.5;color:#94a3b8">Catches contrast, touch targets and spacing drift before handoff.</p></article><article data-b-name="Secondary bento B" style="flex:1;padding:22px;border-radius:20px;background:#1f2430;border:1px solid rgba(255,255,255,0.11)"><h4 style="margin:0 0 6px;font-size:16px;font-weight:600">Works offline</h4><p style="margin:0;font-size:13.5px;line-height:1.5;color:#cbd5e1">9,500+ bundled icons, OFL typefaces, and zero cloud rendering.</p></article></div></section>"##,
    },
    PatternDef {
        id: "handoff-spec-card",
        kit_id: "agent-handoff",
        name: "Agent Handoff Spec Card",
        category: "handoff",
        summary: "Structured token and interaction callout card for Agentation / React Grab coding-agent handoffs.",
        w: 440.0,
        h: 240.0,
        tags: &["handoff", "spec", "agentation", "react-grab", "annotation", "tokens"],
        light_html: r##"<aside data-b-name="Handoff spec" style="display:flex;flex-direction:column;gap:14px;padding:20px;border-radius:14px;background:#ffffff;border:1px solid rgba(15,23,42,0.1);font-family:Geist,sans-serif;color:#0f172a"><div style="display:flex;align-items:center;justify-content:space-between"><span style="font-size:13px;font-weight:600">Component Handoff</span><span style="font-family:'Geist Mono',monospace;font-size:11px;padding:2px 7px;border-radius:6px;background:#f1f5f9;color:#475569">Ready for code</span></div><div style="display:grid;grid-template-columns:110px 1fr;gap:8px 12px;font-size:12.5px"><span style="color:#64748b">Radius</span><span style="font-family:'Geist Mono',monospace">14px outer / 8px inner</span><span style="color:#64748b">Typography</span><span style="font-family:'Geist Mono',monospace">Geist 500 · 14/20px</span><span style="color:#64748b">Motion</span><span style="font-family:'Geist Mono',monospace">180ms cubic-bezier(.22,1,.36,1)</span><span style="color:#64748b">Contrast</span><span style="font-family:'Geist Mono',monospace;color:#047857">AA 7.8:1 verified</span></div></aside>"##,
        dark_html: r##"<aside data-b-name="Handoff spec" style="display:flex;flex-direction:column;gap:14px;padding:20px;border-radius:14px;background:#14161b;border:1px solid rgba(255,255,255,0.1);font-family:Geist,sans-serif;color:#f8fafc"><div style="display:flex;align-items:center;justify-content:space-between"><span style="font-size:13px;font-weight:600">Component Handoff</span><span style="font-family:'Geist Mono',monospace;font-size:11px;padding:2px 7px;border-radius:6px;background:#1e2028;color:#cbd5e1">Ready for code</span></div><div style="display:grid;grid-template-columns:110px 1fr;gap:8px 12px;font-size:12.5px"><span style="color:#94a3b8">Radius</span><span style="font-family:'Geist Mono',monospace">14px outer / 8px inner</span><span style="color:#94a3b8">Typography</span><span style="font-family:'Geist Mono',monospace">Geist 500 · 14/20px</span><span style="color:#94a3b8">Motion</span><span style="font-family:'Geist Mono',monospace">180ms cubic-bezier(.22,1,.36,1)</span><span style="color:#94a3b8">Contrast</span><span style="font-family:'Geist Mono',monospace;color:#34d399">AA 7.8:1 verified</span></div></aside>"##,
    },
    PatternDef {
        id: "sg-card",
        kit_id: "solid-glass",
        name: "Solid Glass Card",
        category: "surfaces",
        summary: "A smoked-glass card: rim light on the top edge, hairline, pulled-down shade; a glass and a solid primary button.",
        w: 500.0,
        h: 330.0,
        tags: &["card", "glass", "solid glass", "surface", "button"],
        light_html: r##"<div data-b-name="Solid Glass card" style="background:radial-gradient(120% 90% at 20% 0%,#d9dce4 0%,#e4e6eb 60%);font-family:Geist,Inter,system-ui,sans-serif;color:#0d0d0d;padding:40px;display:flex;align-items:center;justify-content:center"><article data-b-name="Card" style="background:rgba(247,248,251,0.6);backdrop-filter:blur(26px) saturate(180%);box-shadow:inset 0 1px 0 rgba(255,255,255,0.9),inset 0 0 0 1px rgba(255,255,255,0.35),0 0 0 1px rgba(59,66,83,0.1),0 1px 2px rgba(27,33,48,0.06),0 12px 32px -14px rgba(31,45,76,0.28);border-radius:20px;width:420px;padding:22px;display:flex;flex-direction:column;gap:18px"><div style="display:flex;align-items:center;gap:8px"><span style="background:rgba(255,255,255,0.55);backdrop-filter:blur(14px);box-shadow:inset 0 1px 0 rgba(255,255,255,0.9),0 0 0 1px rgba(59,66,83,0.1),0 1px 2px rgba(27,33,48,0.06);display:inline-flex;align-items:center;gap:6px;height:24px;padding:0 10px;border-radius:999px;font-size:11.5px;font-weight:500;color:#5b5b5b"><span style="width:6px;height:6px;border-radius:999px;background:#1f9d55;flex:none"></span>Finished · 4 min ago</span></div><div style="display:flex;flex-direction:column;gap:6px"><h3 style="margin:0;font-size:18px;line-height:24px;font-weight:600;letter-spacing:-0.015em">Nightly evaluation</h3><p style="margin:0;font-size:13.5px;line-height:20px;color:#5b5b5b">412 of 420 cases passed. Eight regressions in tool use, all on the long-context suite.</p></div><div data-b-name="Actions" style="display:flex;justify-content:flex-end;gap:8px"><button style="border:0;font-family:inherit;cursor:pointer;display:inline-flex;align-items:center;justify-content:center;gap:6px;height:34px;padding:0 14px;border-radius:11px;font-size:13px;font-weight:500;color:#0d0d0d;background:rgba(255,255,255,0.55);backdrop-filter:blur(14px);box-shadow:inset 0 1px 0 rgba(255,255,255,0.9),0 0 0 1px rgba(59,66,83,0.1),0 1px 2px rgba(27,33,48,0.06)">Later</button><button style="border:0;font-family:inherit;cursor:pointer;display:inline-flex;align-items:center;justify-content:center;gap:6px;height:34px;padding:0 14px;border-radius:11px;font-size:13px;font-weight:500;color:#fafafa;background:rgba(22,22,22,0.88);backdrop-filter:blur(14px);box-shadow:inset 0 1px 0 rgba(255,255,255,0.3),inset 0 -1px 0 rgba(0,0,0,0.45),inset 0 0 0 1px rgba(255,255,255,0.07),0 1px 2px rgba(27,33,48,0.06),0 8px 18px -9px rgba(31,45,76,0.28)">Rerun now</button></div></article></div>"##,
        dark_html: r##"<div data-b-name="Solid Glass card" style="background:radial-gradient(120% 90% at 20% 0%,#1b1b1d 0%,#111111 60%);font-family:Geist,Inter,system-ui,sans-serif;color:#fafafa;padding:40px;display:flex;align-items:center;justify-content:center"><article data-b-name="Card" style="background:rgba(48,48,48,0.46);backdrop-filter:blur(26px);box-shadow:inset 0 1px 0 rgba(255,255,255,0.16),inset 0 0 0 1px rgba(255,255,255,0.04),0 0 0 1px rgba(255,255,255,0.06),0 1px 2px rgba(0,0,0,0.1),0 12px 32px -14px rgba(0,0,0,0.6);border-radius:20px;width:420px;padding:22px;display:flex;flex-direction:column;gap:18px"><div style="display:flex;align-items:center;gap:8px"><span style="background:rgba(255,255,255,0.07);backdrop-filter:blur(14px);box-shadow:inset 0 1px 0 rgba(255,255,255,0.16),0 0 0 1px rgba(255,255,255,0.06),0 1px 2px rgba(0,0,0,0.1);display:inline-flex;align-items:center;gap:6px;height:24px;padding:0 10px;border-radius:999px;font-size:11.5px;font-weight:500;color:#a4a4a4"><span style="width:6px;height:6px;border-radius:999px;background:#3ccf7a;flex:none"></span>Finished · 4 min ago</span></div><div style="display:flex;flex-direction:column;gap:6px"><h3 style="margin:0;font-size:18px;line-height:24px;font-weight:600;letter-spacing:-0.015em">Nightly evaluation</h3><p style="margin:0;font-size:13.5px;line-height:20px;color:#a4a4a4">412 of 420 cases passed. Eight regressions in tool use, all on the long-context suite.</p></div><div data-b-name="Actions" style="display:flex;justify-content:flex-end;gap:8px"><button style="border:0;font-family:inherit;cursor:pointer;display:inline-flex;align-items:center;justify-content:center;gap:6px;height:34px;padding:0 14px;border-radius:11px;font-size:13px;font-weight:500;color:#fafafa;background:rgba(255,255,255,0.07);backdrop-filter:blur(14px);box-shadow:inset 0 1px 0 rgba(255,255,255,0.16),0 0 0 1px rgba(255,255,255,0.06),0 1px 2px rgba(0,0,0,0.1)">Later</button><button style="border:0;font-family:inherit;cursor:pointer;display:inline-flex;align-items:center;justify-content:center;gap:6px;height:34px;padding:0 14px;border-radius:11px;font-size:13px;font-weight:500;color:#121212;background:rgba(235,235,235,0.86);backdrop-filter:blur(14px);box-shadow:inset 0 1px 0 #ffffff,inset 0 -1px 0 rgba(0,0,0,0.22),inset 0 0 0 1px rgba(0,0,0,0.07),0 1px 2px rgba(0,0,0,0.1),0 8px 18px -9px rgba(0,0,0,0.6)">Rerun now</button></div></article></div>"##,
    },
    PatternDef {
        id: "sg-menu",
        kit_id: "solid-glass",
        name: "Solid Glass Menu",
        category: "surfaces",
        summary: "The thickest pane: a popover menu with the one chosen state (clear glass, a line of light, a hairline).",
        w: 316.0,
        h: 320.0,
        tags: &["menu", "popover", "dropdown", "glass", "solid glass"],
        light_html: r##"<div data-b-name="Solid Glass menu" style="background:radial-gradient(120% 90% at 20% 0%,#d9dce4 0%,#e4e6eb 60%);font-family:Geist,Inter,system-ui,sans-serif;color:#0d0d0d;padding:40px;display:flex;align-items:center;justify-content:center"><div data-b-name="Menu" style="background:rgba(249,250,252,0.96);backdrop-filter:blur(26px) saturate(180%);box-shadow:inset 0 1px 0 rgba(255,255,255,0.9),inset 0 -1px 0 rgba(59,66,83,0.16),0 0 0 1px rgba(59,66,83,0.1),0 24px 60px -18px rgba(31,45,76,0.28),0 6px 16px -6px rgba(27,33,48,0.14);border-radius:16px;width:236px;padding:6px;display:flex;flex-direction:column;gap:2px"><div style="display:flex;align-items:center;gap:10px;height:32px;padding:0 10px;border-radius:9px;font-size:13px;background:rgba(41,46,56,0.09);box-shadow:inset 0 1px 0 rgba(255,255,255,0.85),0 0 0 1px rgba(41,46,56,0.13)"><span>Rename…</span><span style="margin-left:auto;font-family:'Geist Mono',monospace;font-size:11px;color:#8a8d96">F2</span></div><div style="display:flex;align-items:center;gap:10px;height:32px;padding:0 10px;border-radius:9px;font-size:13px"><span>Duplicate</span><span style="margin-left:auto;font-family:'Geist Mono',monospace;font-size:11px;color:#8a8d96">Ctrl D</span></div><div style="display:flex;align-items:center;gap:10px;height:32px;padding:0 10px;border-radius:9px;font-size:13px"><span>Move to project…</span></div><div style="display:flex;align-items:center;gap:10px;height:32px;padding:0 10px;border-radius:9px;font-size:13px"><span>Copy link</span><span style="margin-left:auto;font-family:'Geist Mono',monospace;font-size:11px;color:#8a8d96">Ctrl L</span></div><div style="height:1px;margin:4px 6px;background:rgba(59,66,83,0.1)"></div><div style="display:flex;align-items:center;gap:10px;height:32px;padding:0 10px;border-radius:9px;font-size:13px;color:#d4351c"><span>Delete session</span></div></div></div>"##,
        dark_html: r##"<div data-b-name="Solid Glass menu" style="background:radial-gradient(120% 90% at 20% 0%,#1b1b1d 0%,#111111 60%);font-family:Geist,Inter,system-ui,sans-serif;color:#fafafa;padding:40px;display:flex;align-items:center;justify-content:center"><div data-b-name="Menu" style="background:rgba(27,27,27,0.96);backdrop-filter:blur(26px);box-shadow:inset 0 1px 0 rgba(255,255,255,0.16),inset 0 -1px 0 rgba(0,0,0,0),0 0 0 1px rgba(255,255,255,0.06),0 24px 60px -18px rgba(0,0,0,0.6),0 6px 16px -6px rgba(0,0,0,0.22);border-radius:16px;width:236px;padding:6px;display:flex;flex-direction:column;gap:2px"><div style="display:flex;align-items:center;gap:10px;height:32px;padding:0 10px;border-radius:9px;font-size:13px;background:rgba(255,255,255,0.07);box-shadow:inset 0 1px 0 rgba(255,255,255,0.11),0 0 0 1px rgba(255,255,255,0.06)"><span>Rename…</span><span style="margin-left:auto;font-family:'Geist Mono',monospace;font-size:11px;color:#6f6f72">F2</span></div><div style="display:flex;align-items:center;gap:10px;height:32px;padding:0 10px;border-radius:9px;font-size:13px"><span>Duplicate</span><span style="margin-left:auto;font-family:'Geist Mono',monospace;font-size:11px;color:#6f6f72">Ctrl D</span></div><div style="display:flex;align-items:center;gap:10px;height:32px;padding:0 10px;border-radius:9px;font-size:13px"><span>Move to project…</span></div><div style="display:flex;align-items:center;gap:10px;height:32px;padding:0 10px;border-radius:9px;font-size:13px"><span>Copy link</span><span style="margin-left:auto;font-family:'Geist Mono',monospace;font-size:11px;color:#6f6f72">Ctrl L</span></div><div style="height:1px;margin:4px 6px;background:rgba(255,255,255,0.06)"></div><div style="display:flex;align-items:center;gap:10px;height:32px;padding:0 10px;border-radius:9px;font-size:13px;color:#ff7a66"><span>Delete session</span></div></div></div>"##,
    },
    PatternDef {
        id: "sg-composer",
        kit_id: "solid-glass",
        name: "Solid Glass Composer",
        category: "ai",
        summary: "An AI prompt composer: a field of clear glass, an attachment tag, the model, context left and a solid send button.",
        w: 640.0,
        h: 230.0,
        tags: &["composer", "chat", "input", "prompt", "ai", "glass", "solid glass"],
        light_html: r##"<div data-b-name="Solid Glass composer" style="background:radial-gradient(120% 90% at 20% 0%,#d9dce4 0%,#e4e6eb 60%);font-family:Geist,Inter,system-ui,sans-serif;color:#0d0d0d;padding:40px;display:flex;align-items:center;justify-content:center"><div data-b-name="Composer" style="background:rgba(247,248,251,0.6);backdrop-filter:blur(26px) saturate(180%);box-shadow:inset 0 1px 0 rgba(255,255,255,0.9),inset 0 0 0 1px rgba(255,255,255,0.35),0 0 0 1px rgba(59,66,83,0.1),0 1px 2px rgba(27,33,48,0.06),0 12px 32px -14px rgba(31,45,76,0.28);border-radius:20px;width:560px;padding:12px;display:flex;flex-direction:column;gap:10px;border-radius:18px"><div data-b-name="Input" style="background:rgba(255,255,255,0.6);box-shadow:inset 0 1px 0 #ffffff,inset 0 0 0 1px rgba(41,46,56,0.14);border-radius:11px;min-height:64px;padding:12px 14px;font-size:14px;line-height:20px;color:#8a8d96">Ask anything, or @ to add a file</div><div style="display:flex;align-items:center;gap:8px"><span data-b-name="Attachment" style="background:rgba(255,255,255,0.55);backdrop-filter:blur(14px);box-shadow:inset 0 1px 0 rgba(255,255,255,0.9),0 0 0 1px rgba(59,66,83,0.1),0 1px 2px rgba(27,33,48,0.06);display:inline-flex;align-items:center;gap:6px;height:28px;padding:0 10px;border-radius:9px;font-size:12px;color:#0d0d0d"><svg width="14" height="14" viewBox="0 0 16 16" fill="none"><path d="M10.5 4.5 5.8 9.2a1.4 1.4 0 0 0 2 2l5-5a2.8 2.8 0 0 0-4-4l-5 5a4.2 4.2 0 0 0 6 6l4.2-4.2" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/></svg>brief.pdf</span><span data-b-name="Model" style="display:inline-flex;align-items:center;gap:6px;height:28px;padding:0 10px;border-radius:9px;font-size:12px;color:#5b5b5b">Opus 5.5 ▾</span><span style="margin-left:auto;font-family:'Geist Mono',monospace;font-size:11px;color:#8a8d96">38% context</span><button aria-label="Send" style="border:0;font-family:inherit;cursor:pointer;display:inline-flex;align-items:center;justify-content:center;gap:6px;height:34px;padding:0 14px;border-radius:11px;font-size:13px;font-weight:500;color:#fafafa;background:rgba(22,22,22,0.88);backdrop-filter:blur(14px);box-shadow:inset 0 1px 0 rgba(255,255,255,0.3),inset 0 -1px 0 rgba(0,0,0,0.45),inset 0 0 0 1px rgba(255,255,255,0.07),0 1px 2px rgba(27,33,48,0.06),0 8px 18px -9px rgba(31,45,76,0.28);width:34px;padding:0;border-radius:999px"><svg width="16" height="16" viewBox="0 0 16 16" fill="none"><path d="M8 13V3M8 3L3.5 7.5M8 3l4.5 4.5" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"/></svg></button></div></div></div>"##,
        dark_html: r##"<div data-b-name="Solid Glass composer" style="background:radial-gradient(120% 90% at 20% 0%,#1b1b1d 0%,#111111 60%);font-family:Geist,Inter,system-ui,sans-serif;color:#fafafa;padding:40px;display:flex;align-items:center;justify-content:center"><div data-b-name="Composer" style="background:rgba(48,48,48,0.46);backdrop-filter:blur(26px);box-shadow:inset 0 1px 0 rgba(255,255,255,0.16),inset 0 0 0 1px rgba(255,255,255,0.04),0 0 0 1px rgba(255,255,255,0.06),0 1px 2px rgba(0,0,0,0.1),0 12px 32px -14px rgba(0,0,0,0.6);border-radius:20px;width:560px;padding:12px;display:flex;flex-direction:column;gap:10px;border-radius:18px"><div data-b-name="Input" style="background:rgba(255,255,255,0.06);box-shadow:inset 0 1px 0 rgba(255,255,255,0.15),inset 0 0 0 1px rgba(255,255,255,0.08);border-radius:11px;min-height:64px;padding:12px 14px;font-size:14px;line-height:20px;color:#6f6f72">Ask anything, or @ to add a file</div><div style="display:flex;align-items:center;gap:8px"><span data-b-name="Attachment" style="background:rgba(255,255,255,0.07);backdrop-filter:blur(14px);box-shadow:inset 0 1px 0 rgba(255,255,255,0.16),0 0 0 1px rgba(255,255,255,0.06),0 1px 2px rgba(0,0,0,0.1);display:inline-flex;align-items:center;gap:6px;height:28px;padding:0 10px;border-radius:9px;font-size:12px;color:#fafafa"><svg width="14" height="14" viewBox="0 0 16 16" fill="none"><path d="M10.5 4.5 5.8 9.2a1.4 1.4 0 0 0 2 2l5-5a2.8 2.8 0 0 0-4-4l-5 5a4.2 4.2 0 0 0 6 6l4.2-4.2" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/></svg>brief.pdf</span><span data-b-name="Model" style="display:inline-flex;align-items:center;gap:6px;height:28px;padding:0 10px;border-radius:9px;font-size:12px;color:#a4a4a4">Opus 5.5 ▾</span><span style="margin-left:auto;font-family:'Geist Mono',monospace;font-size:11px;color:#6f6f72">38% context</span><button aria-label="Send" style="border:0;font-family:inherit;cursor:pointer;display:inline-flex;align-items:center;justify-content:center;gap:6px;height:34px;padding:0 14px;border-radius:11px;font-size:13px;font-weight:500;color:#121212;background:rgba(235,235,235,0.86);backdrop-filter:blur(14px);box-shadow:inset 0 1px 0 #ffffff,inset 0 -1px 0 rgba(0,0,0,0.22),inset 0 0 0 1px rgba(0,0,0,0.07),0 1px 2px rgba(0,0,0,0.1),0 8px 18px -9px rgba(0,0,0,0.6);width:34px;padding:0;border-radius:999px"><svg width="16" height="16" viewBox="0 0 16 16" fill="none"><path d="M8 13V3M8 3L3.5 7.5M8 3l4.5 4.5" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"/></svg></button></div></div></div>"##,
    },
    PatternDef {
        id: "sg-ask-card",
        kit_id: "solid-glass",
        name: "Solid Glass Ask Card",
        category: "ai",
        summary: "The agent asks for a decision: options as grooved radios, the chosen one lit as clear glass.",
        w: 520.0,
        h: 390.0,
        tags: &["ask", "question", "agent", "decision", "radio", "ai", "solid glass"],
        light_html: r##"<div data-b-name="Solid Glass ask card" style="background:radial-gradient(120% 90% at 20% 0%,#d9dce4 0%,#e4e6eb 60%);font-family:Geist,Inter,system-ui,sans-serif;color:#0d0d0d;padding:40px;display:flex;align-items:center;justify-content:center"><article data-b-name="Ask card" style="background:rgba(247,248,251,0.6);backdrop-filter:blur(26px) saturate(180%);box-shadow:inset 0 1px 0 rgba(255,255,255,0.9),inset 0 0 0 1px rgba(255,255,255,0.35),0 0 0 1px rgba(59,66,83,0.1),0 1px 2px rgba(27,33,48,0.06),0 12px 32px -14px rgba(31,45,76,0.28);border-radius:20px;width:440px;padding:20px;display:flex;flex-direction:column;gap:14px"><div style="display:flex;flex-direction:column;gap:4px"><span style="font-size:11.5px;font-weight:500;color:#5b5b5b;letter-spacing:0.01em">The agent needs a decision</span><h3 style="margin:0;font-size:16px;line-height:22px;font-weight:600;letter-spacing:-0.01em">Which branch should the fix go on?</h3></div><div style="display:flex;flex-direction:column;gap:4px"><div style="display:flex;align-items:center;gap:10px;padding:10px 12px;border-radius:11px;font-size:13px;background:rgba(41,46,56,0.09);box-shadow:inset 0 1px 0 rgba(255,255,255,0.85),0 0 0 1px rgba(41,46,56,0.13)"><span style="width:14px;height:14px;border-radius:999px;flex:none;background:rgba(22,22,22,0.88);box-shadow:inset 0 0 0 4px #fafafa,0 0 0 1px rgba(22,22,22,0.88)"></span><span style="display:flex;flex-direction:column;gap:1px"><span style="font-weight:500">A new branch</span><span style="font-size:12px;color:#5b5b5b">fix/token-refresh, from main</span></span></div><div style="display:flex;align-items:center;gap:10px;padding:10px 12px;border-radius:11px;font-size:13px;"><span style="width:14px;height:14px;border-radius:999px;flex:none;box-shadow:inset 0 1px 0 rgba(31,45,76,0.14),inset 0 -1px 0 rgba(255,255,255,0.85);background:rgba(41,46,56,0.09)"></span><span style="display:flex;flex-direction:column;gap:1px"><span style="font-weight:500">The current branch</span><span style="font-size:12px;color:#5b5b5b">feature/sessions, 3 commits ahead</span></span></div><div style="display:flex;align-items:center;gap:10px;padding:10px 12px;border-radius:11px;font-size:13px;"><span style="width:14px;height:14px;border-radius:999px;flex:none;box-shadow:inset 0 1px 0 rgba(31,45,76,0.14),inset 0 -1px 0 rgba(255,255,255,0.85);background:rgba(41,46,56,0.09)"></span><span style="display:flex;flex-direction:column;gap:1px"><span style="font-weight:500">Stop here</span><span style="font-size:12px;color:#5b5b5b">Keep the patch as a file</span></span></div></div><div style="display:flex;justify-content:flex-end;gap:8px"><button style="border:0;font-family:inherit;cursor:pointer;display:inline-flex;align-items:center;justify-content:center;gap:6px;height:34px;padding:0 14px;border-radius:11px;font-size:13px;font-weight:500;color:#5b5b5b;background:transparent">Skip</button><button style="border:0;font-family:inherit;cursor:pointer;display:inline-flex;align-items:center;justify-content:center;gap:6px;height:34px;padding:0 14px;border-radius:11px;font-size:13px;font-weight:500;color:#fafafa;background:rgba(22,22,22,0.88);backdrop-filter:blur(14px);box-shadow:inset 0 1px 0 rgba(255,255,255,0.3),inset 0 -1px 0 rgba(0,0,0,0.45),inset 0 0 0 1px rgba(255,255,255,0.07),0 1px 2px rgba(27,33,48,0.06),0 8px 18px -9px rgba(31,45,76,0.28)">Continue</button></div></article></div>"##,
        dark_html: r##"<div data-b-name="Solid Glass ask card" style="background:radial-gradient(120% 90% at 20% 0%,#1b1b1d 0%,#111111 60%);font-family:Geist,Inter,system-ui,sans-serif;color:#fafafa;padding:40px;display:flex;align-items:center;justify-content:center"><article data-b-name="Ask card" style="background:rgba(48,48,48,0.46);backdrop-filter:blur(26px);box-shadow:inset 0 1px 0 rgba(255,255,255,0.16),inset 0 0 0 1px rgba(255,255,255,0.04),0 0 0 1px rgba(255,255,255,0.06),0 1px 2px rgba(0,0,0,0.1),0 12px 32px -14px rgba(0,0,0,0.6);border-radius:20px;width:440px;padding:20px;display:flex;flex-direction:column;gap:14px"><div style="display:flex;flex-direction:column;gap:4px"><span style="font-size:11.5px;font-weight:500;color:#a4a4a4;letter-spacing:0.01em">The agent needs a decision</span><h3 style="margin:0;font-size:16px;line-height:22px;font-weight:600;letter-spacing:-0.01em">Which branch should the fix go on?</h3></div><div style="display:flex;flex-direction:column;gap:4px"><div style="display:flex;align-items:center;gap:10px;padding:10px 12px;border-radius:11px;font-size:13px;background:rgba(255,255,255,0.07);box-shadow:inset 0 1px 0 rgba(255,255,255,0.11),0 0 0 1px rgba(255,255,255,0.06)"><span style="width:14px;height:14px;border-radius:999px;flex:none;background:rgba(235,235,235,0.86);box-shadow:inset 0 0 0 4px #121212,0 0 0 1px rgba(235,235,235,0.86)"></span><span style="display:flex;flex-direction:column;gap:1px"><span style="font-weight:500">A new branch</span><span style="font-size:12px;color:#a4a4a4">fix/token-refresh, from main</span></span></div><div style="display:flex;align-items:center;gap:10px;padding:10px 12px;border-radius:11px;font-size:13px;"><span style="width:14px;height:14px;border-radius:999px;flex:none;box-shadow:inset 0 1px 0 rgba(0,0,0,0.38),inset 0 -1px 0 rgba(255,255,255,0.09);background:rgba(255,255,255,0.07)"></span><span style="display:flex;flex-direction:column;gap:1px"><span style="font-weight:500">The current branch</span><span style="font-size:12px;color:#a4a4a4">feature/sessions, 3 commits ahead</span></span></div><div style="display:flex;align-items:center;gap:10px;padding:10px 12px;border-radius:11px;font-size:13px;"><span style="width:14px;height:14px;border-radius:999px;flex:none;box-shadow:inset 0 1px 0 rgba(0,0,0,0.38),inset 0 -1px 0 rgba(255,255,255,0.09);background:rgba(255,255,255,0.07)"></span><span style="display:flex;flex-direction:column;gap:1px"><span style="font-weight:500">Stop here</span><span style="font-size:12px;color:#a4a4a4">Keep the patch as a file</span></span></div></div><div style="display:flex;justify-content:flex-end;gap:8px"><button style="border:0;font-family:inherit;cursor:pointer;display:inline-flex;align-items:center;justify-content:center;gap:6px;height:34px;padding:0 14px;border-radius:11px;font-size:13px;font-weight:500;color:#a4a4a4;background:transparent">Skip</button><button style="border:0;font-family:inherit;cursor:pointer;display:inline-flex;align-items:center;justify-content:center;gap:6px;height:34px;padding:0 14px;border-radius:11px;font-size:13px;font-weight:500;color:#121212;background:rgba(235,235,235,0.86);backdrop-filter:blur(14px);box-shadow:inset 0 1px 0 #ffffff,inset 0 -1px 0 rgba(0,0,0,0.22),inset 0 0 0 1px rgba(0,0,0,0.07),0 1px 2px rgba(0,0,0,0.1),0 8px 18px -9px rgba(0,0,0,0.6)">Continue</button></div></article></div>"##,
    },
    PatternDef {
        id: "sg-tool-steps",
        kit_id: "solid-glass",
        name: "Solid Glass Tool Steps",
        category: "ai",
        summary: "What an agent is doing: finished steps with a hue, the running one lit, queued ones as grooves.",
        w: 520.0,
        h: 340.0,
        tags: &["steps", "tools", "progress", "agent", "status", "ai", "solid glass"],
        light_html: r##"<div data-b-name="Solid Glass tool steps" style="background:radial-gradient(120% 90% at 20% 0%,#d9dce4 0%,#e4e6eb 60%);font-family:Geist,Inter,system-ui,sans-serif;color:#0d0d0d;padding:40px;display:flex;align-items:center;justify-content:center"><section data-b-name="Tool steps" style="background:rgba(247,248,251,0.6);backdrop-filter:blur(26px) saturate(180%);box-shadow:inset 0 1px 0 rgba(255,255,255,0.9),inset 0 0 0 1px rgba(255,255,255,0.35),0 0 0 1px rgba(59,66,83,0.1),0 1px 2px rgba(27,33,48,0.06),0 12px 32px -14px rgba(31,45,76,0.28);border-radius:20px;width:440px;padding:10px;display:flex;flex-direction:column;gap:2px"><div style="display:flex;align-items:center;justify-content:space-between;padding:8px 12px 10px"><span style="font-size:13px;font-weight:600">Refactor the session store</span><span style="font-size:12px;color:#5b5b5b">3 of 5</span></div><div style="display:flex;align-items:center;gap:12px;height:36px;padding:0 12px;border-radius:10px;"><span style="width:18px;height:18px;border-radius:999px;display:flex;align-items:center;justify-content:center;background:#1f9d55;color:#fff;flex:none"><svg width="10" height="10" viewBox="0 0 10 10" fill="none"><path d="M2 5.2 4.1 7.3 8 3" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/></svg></span><span style="font-size:13px;">Read 14 files</span><span style="margin-left:auto;font-family:'Geist Mono',monospace;font-size:11.5px;color:#8a8d96">1.2 s</span></div><div style="display:flex;align-items:center;gap:12px;height:36px;padding:0 12px;border-radius:10px;"><span style="width:18px;height:18px;border-radius:999px;display:flex;align-items:center;justify-content:center;background:#1f9d55;color:#fff;flex:none"><svg width="10" height="10" viewBox="0 0 10 10" fill="none"><path d="M2 5.2 4.1 7.3 8 3" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/></svg></span><span style="font-size:13px;">Plan the change</span><span style="margin-left:auto;font-family:'Geist Mono',monospace;font-size:11.5px;color:#8a8d96">4.8 s</span></div><div style="display:flex;align-items:center;gap:12px;height:36px;padding:0 12px;border-radius:10px;"><span style="width:18px;height:18px;border-radius:999px;display:flex;align-items:center;justify-content:center;background:#1f9d55;color:#fff;flex:none"><svg width="10" height="10" viewBox="0 0 10 10" fill="none"><path d="M2 5.2 4.1 7.3 8 3" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/></svg></span><span style="font-size:13px;">Edit session.ts</span><span style="margin-left:auto;font-family:'Geist Mono',monospace;font-size:11.5px;color:#8a8d96">0.6 s</span></div><div style="display:flex;align-items:center;gap:12px;height:36px;padding:0 12px;border-radius:10px;background:rgba(41,46,56,0.09);box-shadow:inset 0 1px 0 rgba(255,255,255,0.85),0 0 0 1px rgba(41,46,56,0.13)"><span style="width:18px;height:18px;border-radius:999px;flex:none;box-shadow:inset 0 0 0 2px rgba(41,46,56,0.09);border:2px solid #2f6fde;border-right-color:transparent;box-sizing:border-box"></span><span style="font-size:13px;font-weight:500">Run the test suite</span><span style="margin-left:auto;font-family:'Geist Mono',monospace;font-size:11.5px;color:#8a8d96">running</span></div><div style="display:flex;align-items:center;gap:12px;height:36px;padding:0 12px;border-radius:10px;"><span style="width:18px;height:18px;border-radius:999px;flex:none;box-sizing:border-box;box-shadow:inset 0 1px 0 rgba(31,45,76,0.14),inset 0 -1px 0 rgba(255,255,255,0.85);background:rgba(41,46,56,0.09)"></span><span style="font-size:13px;">Write the summary</span><span style="margin-left:auto;font-family:'Geist Mono',monospace;font-size:11.5px;color:#8a8d96">queued</span></div></section></div>"##,
        dark_html: r##"<div data-b-name="Solid Glass tool steps" style="background:radial-gradient(120% 90% at 20% 0%,#1b1b1d 0%,#111111 60%);font-family:Geist,Inter,system-ui,sans-serif;color:#fafafa;padding:40px;display:flex;align-items:center;justify-content:center"><section data-b-name="Tool steps" style="background:rgba(48,48,48,0.46);backdrop-filter:blur(26px);box-shadow:inset 0 1px 0 rgba(255,255,255,0.16),inset 0 0 0 1px rgba(255,255,255,0.04),0 0 0 1px rgba(255,255,255,0.06),0 1px 2px rgba(0,0,0,0.1),0 12px 32px -14px rgba(0,0,0,0.6);border-radius:20px;width:440px;padding:10px;display:flex;flex-direction:column;gap:2px"><div style="display:flex;align-items:center;justify-content:space-between;padding:8px 12px 10px"><span style="font-size:13px;font-weight:600">Refactor the session store</span><span style="font-size:12px;color:#a4a4a4">3 of 5</span></div><div style="display:flex;align-items:center;gap:12px;height:36px;padding:0 12px;border-radius:10px;"><span style="width:18px;height:18px;border-radius:999px;display:flex;align-items:center;justify-content:center;background:#3ccf7a;color:#fff;flex:none"><svg width="10" height="10" viewBox="0 0 10 10" fill="none"><path d="M2 5.2 4.1 7.3 8 3" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/></svg></span><span style="font-size:13px;">Read 14 files</span><span style="margin-left:auto;font-family:'Geist Mono',monospace;font-size:11.5px;color:#6f6f72">1.2 s</span></div><div style="display:flex;align-items:center;gap:12px;height:36px;padding:0 12px;border-radius:10px;"><span style="width:18px;height:18px;border-radius:999px;display:flex;align-items:center;justify-content:center;background:#3ccf7a;color:#fff;flex:none"><svg width="10" height="10" viewBox="0 0 10 10" fill="none"><path d="M2 5.2 4.1 7.3 8 3" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/></svg></span><span style="font-size:13px;">Plan the change</span><span style="margin-left:auto;font-family:'Geist Mono',monospace;font-size:11.5px;color:#6f6f72">4.8 s</span></div><div style="display:flex;align-items:center;gap:12px;height:36px;padding:0 12px;border-radius:10px;"><span style="width:18px;height:18px;border-radius:999px;display:flex;align-items:center;justify-content:center;background:#3ccf7a;color:#fff;flex:none"><svg width="10" height="10" viewBox="0 0 10 10" fill="none"><path d="M2 5.2 4.1 7.3 8 3" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/></svg></span><span style="font-size:13px;">Edit session.ts</span><span style="margin-left:auto;font-family:'Geist Mono',monospace;font-size:11.5px;color:#6f6f72">0.6 s</span></div><div style="display:flex;align-items:center;gap:12px;height:36px;padding:0 12px;border-radius:10px;background:rgba(255,255,255,0.07);box-shadow:inset 0 1px 0 rgba(255,255,255,0.11),0 0 0 1px rgba(255,255,255,0.06)"><span style="width:18px;height:18px;border-radius:999px;flex:none;box-shadow:inset 0 0 0 2px rgba(255,255,255,0.07);border:2px solid #6ea0ff;border-right-color:transparent;box-sizing:border-box"></span><span style="font-size:13px;font-weight:500">Run the test suite</span><span style="margin-left:auto;font-family:'Geist Mono',monospace;font-size:11.5px;color:#6f6f72">running</span></div><div style="display:flex;align-items:center;gap:12px;height:36px;padding:0 12px;border-radius:10px;"><span style="width:18px;height:18px;border-radius:999px;flex:none;box-sizing:border-box;box-shadow:inset 0 1px 0 rgba(0,0,0,0.38),inset 0 -1px 0 rgba(255,255,255,0.09);background:rgba(255,255,255,0.07)"></span><span style="font-size:13px;">Write the summary</span><span style="margin-left:auto;font-family:'Geist Mono',monospace;font-size:11.5px;color:#6f6f72">queued</span></div></section></div>"##,
    },
    PatternDef {
        id: "sg-agent-workspace",
        kit_id: "solid-glass",
        name: "Solid Glass Agent Workspace",
        category: "ai",
        summary: "A whole screen: sessions in a thin panel, the thread with a glass bubble and tool steps, the composer at the foot.",
        w: 1100.0,
        h: 640.0,
        tags: &["workspace", "agent", "chat", "app", "sidebar", "dashboard", "ai", "solid glass"],
        light_html: r##"<div data-b-name="Solid Glass agent workspace" style="background:radial-gradient(120% 90% at 20% 0%,#d9dce4 0%,#e4e6eb 60%);font-family:Geist,Inter,system-ui,sans-serif;color:#0d0d0d;padding:40px;display:flex;align-items:center;justify-content:center;padding:20px;align-items:stretch;gap:16px;height:640px;box-sizing:border-box"><aside data-b-name="Sessions" style="background:rgba(245,247,250,0.44);backdrop-filter:blur(26px) saturate(180%);box-shadow:inset 0 1px 0 rgba(255,255,255,0.9),inset 0 0 0 1px rgba(255,255,255,0.35),0 0 0 1px rgba(59,66,83,0.1),0 1px 2px rgba(27,33,48,0.06),0 12px 32px -14px rgba(31,45,76,0.28);border-radius:16px;width:232px;flex:none;padding:12px;display:flex;flex-direction:column;gap:4px"><div style="display:flex;align-items:center;gap:8px;padding:4px 8px 12px"><span style="width:22px;height:22px;border-radius:7px;background:rgba(22,22,22,0.88)"></span><span style="font-size:14px;font-weight:600;letter-spacing:-0.01em">Workspace</span></div><div style="display:flex;align-items:center;gap:8px;height:32px;padding:0 10px;border-radius:9px;font-size:13px;background:rgba(41,46,56,0.09);box-shadow:inset 0 1px 0 rgba(255,255,255,0.85),0 0 0 1px rgba(41,46,56,0.13)"><span style="width:7px;height:7px;border-radius:999px;background:#2f6fde;flex:none"></span><span>Session store refactor</span></div><div style="display:flex;align-items:center;gap:8px;height:32px;padding:0 10px;border-radius:9px;font-size:13px"><span style="width:7px;height:7px;border-radius:999px;background:#1f9d55;flex:none"></span><span>Nightly evaluation</span></div><div style="display:flex;align-items:center;gap:8px;height:32px;padding:0 10px;border-radius:9px;font-size:13px"><span style="width:7px;height:7px;border-radius:999px;background:#1f9d55;flex:none"></span><span>Docs for the CLI</span></div><div style="display:flex;align-items:center;gap:8px;height:32px;padding:0 10px;border-radius:9px;font-size:13px;color:#5b5b5b"><span style="width:7px;height:7px;border-radius:999px;background:#8a8d96;flex:none"></span><span>Onboarding copy</span></div><div style="margin-top:auto;display:flex;align-items:center;gap:8px;height:32px;padding:0 10px;border-radius:9px;font-size:13px;color:#5b5b5b"><span>Background tasks</span><span style="margin-left:auto;font-family:'Geist Mono',monospace;font-size:11px">2</span></div></aside><main data-b-name="Thread" style="flex:1;min-width:0;display:flex;flex-direction:column;gap:14px;padding:8px 8px 0"><div style="background:rgba(255,255,255,0.55);backdrop-filter:blur(14px);box-shadow:inset 0 1px 0 rgba(255,255,255,0.9),0 0 0 1px rgba(59,66,83,0.1),0 1px 2px rgba(27,33,48,0.06);align-self:flex-end;max-width:420px;padding:10px 14px;border-radius:14px;font-size:13.5px;line-height:20px">Move the session store to the new cache and keep the old API working.</div><p style="margin:0;max-width:560px;font-size:13.5px;line-height:21px;color:#0d0d0d">I read the store and its 14 callers. The cache can sit behind the same interface, so nothing outside <span style="font-family:'Geist Mono',monospace;font-size:12.5px">session.ts</span> has to change. Running the tests now.</p><div style="background:rgba(247,248,251,0.6);backdrop-filter:blur(26px) saturate(180%);box-shadow:inset 0 1px 0 rgba(255,255,255,0.9),inset 0 0 0 1px rgba(255,255,255,0.35),0 0 0 1px rgba(59,66,83,0.1),0 1px 2px rgba(27,33,48,0.06),0 12px 32px -14px rgba(31,45,76,0.28);border-radius:20px;border-radius:14px;padding:6px;max-width:560px;display:flex;flex-direction:column;gap:2px"><div style="display:flex;align-items:center;gap:10px;height:32px;padding:0 10px;font-size:12.5px"><span style="width:7px;height:7px;border-radius:999px;background:#1f9d55;flex:none"></span><span>Edited session.ts</span><span style="margin-left:auto;font-family:'Geist Mono',monospace;font-size:11px;color:#1f9d55">+48 −31</span></div><div style="display:flex;align-items:center;gap:10px;height:32px;padding:0 10px;border-radius:9px;font-size:12.5px;background:rgba(41,46,56,0.09);box-shadow:inset 0 1px 0 rgba(255,255,255,0.85),0 0 0 1px rgba(41,46,56,0.13)"><span style="width:7px;height:7px;border-radius:999px;background:#2f6fde;flex:none"></span><span>Running the test suite</span><span style="margin-left:auto;font-family:'Geist Mono',monospace;font-size:11px;color:#8a8d96">212 / 640</span></div></div><div style="margin-top:auto;display:flex;justify-content:center;padding-bottom:8px"><div data-b-name="Composer" style="background:rgba(247,248,251,0.6);backdrop-filter:blur(26px) saturate(180%);box-shadow:inset 0 1px 0 rgba(255,255,255,0.9),inset 0 0 0 1px rgba(255,255,255,0.35),0 0 0 1px rgba(59,66,83,0.1),0 1px 2px rgba(27,33,48,0.06),0 12px 32px -14px rgba(31,45,76,0.28);border-radius:20px;width:620px;padding:12px;display:flex;flex-direction:column;gap:10px;border-radius:18px"><div data-b-name="Input" style="background:rgba(255,255,255,0.6);box-shadow:inset 0 1px 0 #ffffff,inset 0 0 0 1px rgba(41,46,56,0.14);border-radius:11px;min-height:64px;padding:12px 14px;font-size:14px;line-height:20px;color:#8a8d96">Ask anything, or @ to add a file</div><div style="display:flex;align-items:center;gap:8px"><span data-b-name="Attachment" style="background:rgba(255,255,255,0.55);backdrop-filter:blur(14px);box-shadow:inset 0 1px 0 rgba(255,255,255,0.9),0 0 0 1px rgba(59,66,83,0.1),0 1px 2px rgba(27,33,48,0.06);display:inline-flex;align-items:center;gap:6px;height:28px;padding:0 10px;border-radius:9px;font-size:12px;color:#0d0d0d"><svg width="14" height="14" viewBox="0 0 16 16" fill="none"><path d="M10.5 4.5 5.8 9.2a1.4 1.4 0 0 0 2 2l5-5a2.8 2.8 0 0 0-4-4l-5 5a4.2 4.2 0 0 0 6 6l4.2-4.2" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/></svg>brief.pdf</span><span data-b-name="Model" style="display:inline-flex;align-items:center;gap:6px;height:28px;padding:0 10px;border-radius:9px;font-size:12px;color:#5b5b5b">Opus 5.5 ▾</span><span style="margin-left:auto;font-family:'Geist Mono',monospace;font-size:11px;color:#8a8d96">38% context</span><button aria-label="Send" style="border:0;font-family:inherit;cursor:pointer;display:inline-flex;align-items:center;justify-content:center;gap:6px;height:34px;padding:0 14px;border-radius:11px;font-size:13px;font-weight:500;color:#fafafa;background:rgba(22,22,22,0.88);backdrop-filter:blur(14px);box-shadow:inset 0 1px 0 rgba(255,255,255,0.3),inset 0 -1px 0 rgba(0,0,0,0.45),inset 0 0 0 1px rgba(255,255,255,0.07),0 1px 2px rgba(27,33,48,0.06),0 8px 18px -9px rgba(31,45,76,0.28);width:34px;padding:0;border-radius:999px"><svg width="16" height="16" viewBox="0 0 16 16" fill="none"><path d="M8 13V3M8 3L3.5 7.5M8 3l4.5 4.5" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"/></svg></button></div></div></div></main></div>"##,
        dark_html: r##"<div data-b-name="Solid Glass agent workspace" style="background:radial-gradient(120% 90% at 20% 0%,#1b1b1d 0%,#111111 60%);font-family:Geist,Inter,system-ui,sans-serif;color:#fafafa;padding:40px;display:flex;align-items:center;justify-content:center;padding:20px;align-items:stretch;gap:16px;height:640px;box-sizing:border-box"><aside data-b-name="Sessions" style="background:rgba(255,255,255,0.045);backdrop-filter:blur(26px);box-shadow:inset 0 1px 0 rgba(255,255,255,0.16),inset 0 0 0 1px rgba(255,255,255,0.04),0 0 0 1px rgba(255,255,255,0.06),0 1px 2px rgba(0,0,0,0.1),0 12px 32px -14px rgba(0,0,0,0.6);border-radius:16px;width:232px;flex:none;padding:12px;display:flex;flex-direction:column;gap:4px"><div style="display:flex;align-items:center;gap:8px;padding:4px 8px 12px"><span style="width:22px;height:22px;border-radius:7px;background:rgba(235,235,235,0.86)"></span><span style="font-size:14px;font-weight:600;letter-spacing:-0.01em">Workspace</span></div><div style="display:flex;align-items:center;gap:8px;height:32px;padding:0 10px;border-radius:9px;font-size:13px;background:rgba(255,255,255,0.07);box-shadow:inset 0 1px 0 rgba(255,255,255,0.11),0 0 0 1px rgba(255,255,255,0.06)"><span style="width:7px;height:7px;border-radius:999px;background:#6ea0ff;flex:none"></span><span>Session store refactor</span></div><div style="display:flex;align-items:center;gap:8px;height:32px;padding:0 10px;border-radius:9px;font-size:13px"><span style="width:7px;height:7px;border-radius:999px;background:#3ccf7a;flex:none"></span><span>Nightly evaluation</span></div><div style="display:flex;align-items:center;gap:8px;height:32px;padding:0 10px;border-radius:9px;font-size:13px"><span style="width:7px;height:7px;border-radius:999px;background:#3ccf7a;flex:none"></span><span>Docs for the CLI</span></div><div style="display:flex;align-items:center;gap:8px;height:32px;padding:0 10px;border-radius:9px;font-size:13px;color:#a4a4a4"><span style="width:7px;height:7px;border-radius:999px;background:#6f6f72;flex:none"></span><span>Onboarding copy</span></div><div style="margin-top:auto;display:flex;align-items:center;gap:8px;height:32px;padding:0 10px;border-radius:9px;font-size:13px;color:#a4a4a4"><span>Background tasks</span><span style="margin-left:auto;font-family:'Geist Mono',monospace;font-size:11px">2</span></div></aside><main data-b-name="Thread" style="flex:1;min-width:0;display:flex;flex-direction:column;gap:14px;padding:8px 8px 0"><div style="background:rgba(255,255,255,0.07);backdrop-filter:blur(14px);box-shadow:inset 0 1px 0 rgba(255,255,255,0.16),0 0 0 1px rgba(255,255,255,0.06),0 1px 2px rgba(0,0,0,0.1);align-self:flex-end;max-width:420px;padding:10px 14px;border-radius:14px;font-size:13.5px;line-height:20px">Move the session store to the new cache and keep the old API working.</div><p style="margin:0;max-width:560px;font-size:13.5px;line-height:21px;color:#fafafa">I read the store and its 14 callers. The cache can sit behind the same interface, so nothing outside <span style="font-family:'Geist Mono',monospace;font-size:12.5px">session.ts</span> has to change. Running the tests now.</p><div style="background:rgba(48,48,48,0.46);backdrop-filter:blur(26px);box-shadow:inset 0 1px 0 rgba(255,255,255,0.16),inset 0 0 0 1px rgba(255,255,255,0.04),0 0 0 1px rgba(255,255,255,0.06),0 1px 2px rgba(0,0,0,0.1),0 12px 32px -14px rgba(0,0,0,0.6);border-radius:20px;border-radius:14px;padding:6px;max-width:560px;display:flex;flex-direction:column;gap:2px"><div style="display:flex;align-items:center;gap:10px;height:32px;padding:0 10px;font-size:12.5px"><span style="width:7px;height:7px;border-radius:999px;background:#3ccf7a;flex:none"></span><span>Edited session.ts</span><span style="margin-left:auto;font-family:'Geist Mono',monospace;font-size:11px;color:#3ccf7a">+48 −31</span></div><div style="display:flex;align-items:center;gap:10px;height:32px;padding:0 10px;border-radius:9px;font-size:12.5px;background:rgba(255,255,255,0.07);box-shadow:inset 0 1px 0 rgba(255,255,255,0.11),0 0 0 1px rgba(255,255,255,0.06)"><span style="width:7px;height:7px;border-radius:999px;background:#6ea0ff;flex:none"></span><span>Running the test suite</span><span style="margin-left:auto;font-family:'Geist Mono',monospace;font-size:11px;color:#6f6f72">212 / 640</span></div></div><div style="margin-top:auto;display:flex;justify-content:center;padding-bottom:8px"><div data-b-name="Composer" style="background:rgba(48,48,48,0.46);backdrop-filter:blur(26px);box-shadow:inset 0 1px 0 rgba(255,255,255,0.16),inset 0 0 0 1px rgba(255,255,255,0.04),0 0 0 1px rgba(255,255,255,0.06),0 1px 2px rgba(0,0,0,0.1),0 12px 32px -14px rgba(0,0,0,0.6);border-radius:20px;width:620px;padding:12px;display:flex;flex-direction:column;gap:10px;border-radius:18px"><div data-b-name="Input" style="background:rgba(255,255,255,0.06);box-shadow:inset 0 1px 0 rgba(255,255,255,0.15),inset 0 0 0 1px rgba(255,255,255,0.08);border-radius:11px;min-height:64px;padding:12px 14px;font-size:14px;line-height:20px;color:#6f6f72">Ask anything, or @ to add a file</div><div style="display:flex;align-items:center;gap:8px"><span data-b-name="Attachment" style="background:rgba(255,255,255,0.07);backdrop-filter:blur(14px);box-shadow:inset 0 1px 0 rgba(255,255,255,0.16),0 0 0 1px rgba(255,255,255,0.06),0 1px 2px rgba(0,0,0,0.1);display:inline-flex;align-items:center;gap:6px;height:28px;padding:0 10px;border-radius:9px;font-size:12px;color:#fafafa"><svg width="14" height="14" viewBox="0 0 16 16" fill="none"><path d="M10.5 4.5 5.8 9.2a1.4 1.4 0 0 0 2 2l5-5a2.8 2.8 0 0 0-4-4l-5 5a4.2 4.2 0 0 0 6 6l4.2-4.2" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/></svg>brief.pdf</span><span data-b-name="Model" style="display:inline-flex;align-items:center;gap:6px;height:28px;padding:0 10px;border-radius:9px;font-size:12px;color:#a4a4a4">Opus 5.5 ▾</span><span style="margin-left:auto;font-family:'Geist Mono',monospace;font-size:11px;color:#6f6f72">38% context</span><button aria-label="Send" style="border:0;font-family:inherit;cursor:pointer;display:inline-flex;align-items:center;justify-content:center;gap:6px;height:34px;padding:0 14px;border-radius:11px;font-size:13px;font-weight:500;color:#121212;background:rgba(235,235,235,0.86);backdrop-filter:blur(14px);box-shadow:inset 0 1px 0 #ffffff,inset 0 -1px 0 rgba(0,0,0,0.22),inset 0 0 0 1px rgba(0,0,0,0.07),0 1px 2px rgba(0,0,0,0.1),0 8px 18px -9px rgba(0,0,0,0.6);width:34px;padding:0;border-radius:999px"><svg width="16" height="16" viewBox="0 0 16 16" fill="none"><path d="M8 13V3M8 3L3.5 7.5M8 3l4.5 4.5" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"/></svg></button></div></div></div></main></div>"##,
    },
];

/// Every pattern: the kits' own and the Effects kit.
fn patterns() -> impl Iterator<Item = &'static PatternDef> {
    PATTERNS.iter().chain(effects::EFFECTS.iter()).chain(bklit::BKLIT.iter()).chain(editorial::EDITORIAL.iter())
}

fn bundled_pattern_metas() -> Vec<DesignPatternMeta> {
    patterns()
        .map(|p| DesignPatternMeta {
            id: p.id.into(),
            kit_id: p.kit_id.into(),
            name: p.name.into(),
            category: p.category.into(),
            summary: p.summary.into(),
            default_width: p.w,
            default_height: p.h,
            tags: p.tags.iter().map(|t| (*t).into()).collect(),
        })
        .collect()
}

/// A pattern installed in the library (D-200): its listing and where its HTML lives.
struct LibPattern {
    meta: DesignPatternMeta,
    light: std::path::PathBuf,
    dark: Option<std::path::PathBuf>,
}

/// The library's kits, read from each kit's `kit.json`.
fn library_kits() -> Vec<(DesignKit, Vec<LibPattern>)> {
    use crate::library::Kind;
    let Some(lib) = crate::library::global() else { return Vec::new() };
    lib.of_kind(Kind::Kit)
        .into_iter()
        .filter_map(|it| {
            let dir = lib.dir(Kind::Kit).join(&it.slug);
            let v: Value = serde_json::from_slice(&std::fs::read(dir.join("kit.json")).ok()?).ok()?;
            let pats: Vec<LibPattern> = v["patterns"]
                .as_array()?
                .iter()
                .filter_map(|p| {
                    let id = p["id"].as_str()?.to_owned();
                    let ps = id.rsplit('/').next()?.to_owned();
                    let light = dir.join(format!("{ps}.light.html"));
                    let dark = p["dark"].as_bool().unwrap_or(false).then(|| dir.join(format!("{ps}.dark.html")));
                    let tags = p["tags"].as_array().map(|a| a.iter().filter_map(|t| t.as_str().map(str::to_owned)).collect()).unwrap_or_default();
                    let meta = DesignPatternMeta {
                        id,
                        kit_id: it.slug.clone(),
                        name: p["name"].as_str().unwrap_or(&ps).to_owned(),
                        category: "library".into(),
                        summary: format!("{} (from {})", p["summary"].as_str().unwrap_or_default(), p["source"].as_str().unwrap_or(&it.source)),
                        default_width: p["width"].as_f64().unwrap_or(640.0),
                        default_height: p["height"].as_f64().unwrap_or(400.0),
                        tags,
                    };
                    Some(LibPattern { meta, light, dark })
                })
                .collect();
            let kit = DesignKit {
                id: it.slug.clone(),
                name: it.name.clone(),
                category: "library".into(),
                summary: it.summary.clone(),
                inspiration: format!("{} ({}), installed in your library", it.source, it.license),
                rules: vec![],
                pattern_ids: pats.iter().map(|p| p.meta.id.clone()).collect(),
            };
            Some((kit, pats))
        })
        .collect()
}

/// Every kit: Beryl's own, then the library's.
pub fn all_kits() -> Vec<DesignKit> {
    let mut v = bundled_kits();
    v.extend(library_kits().into_iter().map(|(k, _)| k));
    v
}

/// Every pattern: Beryl's own, then the library's.
pub fn all_pattern_metas() -> Vec<DesignPatternMeta> {
    let mut v = bundled_pattern_metas();
    v.extend(library_kits().into_iter().flat_map(|(_, ps)| ps.into_iter().map(|p| p.meta)));
    v
}

fn library_payload(p: &LibPattern, dark: bool) -> Result<DesignPatternPayload, String> {
    let path = if dark { p.dark.as_ref().unwrap_or(&p.light) } else { &p.light };
    let html = std::fs::read_to_string(path).map_err(|e| format!("library pattern {}: {e}", p.meta.id))?;
    Ok(DesignPatternPayload {
        id: p.meta.id.clone(),
        kit_id: p.meta.kit_id.clone(),
        name: p.meta.name.clone(),
        theme: if dark && p.dark.is_some() { "dark".into() } else { "light".into() },
        default_width: p.meta.default_width,
        default_height: p.meta.default_height,
        html,
    })
}

pub fn list_kits_json(category: Option<&str>) -> Value {
    let filter = category.map(|s| s.trim().to_ascii_lowercase()).filter(|s| !s.is_empty());
    let kits: Vec<DesignKit> = all_kits()
        .into_iter()
        .filter(|k| {
            filter.as_deref().is_none_or(|f| {
                k.category.eq_ignore_ascii_case(f)
                    || k.id.to_ascii_lowercase().contains(f)
                    || k.name.to_ascii_lowercase().contains(f)
            })
        })
        .collect();
    let patterns = all_pattern_metas();
    json!({
        "kits": kits,
        "patterns": patterns,
        "note": "Call get_design_pattern(id, theme?) to fetch ready-to-insert HTML/CSS blueprints for write_html or create_frame."
    })
}

pub fn get_pattern(query_or_id: &str, theme: Option<&str>) -> Result<DesignPatternPayload, String> {
    let q = query_or_id.trim().to_ascii_lowercase();
    if q.is_empty() {
        return Err("pass a pattern id or search query; list_design_kits shows all patterns".into());
    }
    let dark = theme.is_some_and(|t| t.trim().eq_ignore_ascii_case("dark"));
    let lib: Vec<LibPattern> = library_kits().into_iter().flat_map(|(_, ps)| ps).collect();
    if let Some(p) = lib.iter().find(|p| p.meta.id.eq_ignore_ascii_case(&q)) {
        return library_payload(p, dark);
    }
    let exact = patterns().find(|p| p.id.eq_ignore_ascii_case(&q));
    let found = exact.or_else(|| {
        let words: Vec<&str> = q.split_whitespace().collect();
        patterns()
            .filter_map(|p| {
                let hay = format!("{} {} {} {} {}", p.id, p.kit_id, p.name, p.summary, p.tags.join(" ")).to_ascii_lowercase();
                let score = words.iter().filter(|w| hay.contains(**w)).count();
                (score > 0).then_some((score, p))
            })
            .max_by_key(|(score, _)| *score)
            .map(|(_, p)| p)
    });
    // A library pattern that matches more words than the best bundled one wins.
    if exact.is_none() {
        let words: Vec<&str> = q.split_whitespace().collect();
        let score = |hay: String| words.iter().filter(|w| hay.to_ascii_lowercase().contains(**w)).count();
        let bundled = found.map_or(0, |p| score(format!("{} {} {} {} {}", p.id, p.kit_id, p.name, p.summary, p.tags.join(" "))));
        if let Some((n, lp)) = lib.iter().map(|p| (score(format!("{} {} {} {} {}", p.meta.id, p.meta.kit_id, p.meta.name, p.meta.summary, p.meta.tags.join(" "))), p)).max_by_key(|(n, _)| *n)
            && n > bundled {
                return library_payload(lp, dark);
            }
    }
    let Some(p) = found else {
        let ids: Vec<&str> = patterns().map(|p| p.id).collect();
        return Err(format!("no pattern matching \"{query_or_id}\"; available: {}", ids.join(", ")));
    };
    Ok(DesignPatternPayload {
        id: p.id.into(),
        kit_id: p.kit_id.into(),
        name: p.name.into(),
        theme: if dark { "dark".into() } else { "light".into() },
        default_width: p.w,
        default_height: p.h,
        html: if dark { p.dark_html.into() } else { p.light_html.into() },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pattern_passes_sanitizer_with_zero_drops() {
        for p in patterns() {
            for (label, html) in [("light", p.light_html), ("dark", p.dark_html)] {
                let parsed = beryl_core::sanitize::parse(html);
                assert!(
                    parsed.dropped.is_empty(),
                    "pattern {} ({label}) had dropped items: {:?}",
                    p.id,
                    parsed.dropped
                );
                assert!(!parsed.roots.is_empty(), "pattern {} ({label}) parsed empty", p.id);
            }
        }
    }

    /// A button keeps the browser's bevelled border and system font unless told otherwise.
    #[test]
    fn effects_keep_every_keyframes_rule_and_name_their_source() {
        for p in effects::EFFECTS {
            assert!(p.summary.contains("MIT)"), "{} must name its MIT source", p.id);
            for html in [p.light_html, p.dark_html] {
                let written = html.matches("@keyframes").count();
                let kept = beryl_core::motion::in_html(html).len();
                assert_eq!(written, kept, "{}: a @keyframes rule would be dropped", p.id);
            }
        }
        assert!(get_pattern("border beam", None).unwrap().id == "fx-border-beam");
        assert!(get_pattern("marquee logos", Some("dark")).unwrap().id == "fx-logo-marquee");
    }

    #[test]
    fn every_button_resets_border_and_font() {
        for p in patterns() {
            for html in [p.light_html, p.dark_html] {
                for b in html.split("<button").skip(1) {
                    let style = b.split('>').next().unwrap_or("");
                    assert!(style.contains("border"), "{}: a button without a border style", p.id);
                    assert!(style.contains("font-family"), "{}: a button without a font", p.id);
                }
            }
        }
    }

    #[test]
    fn kits_reference_valid_patterns_and_query_works() {
        // Beryl's own kits only: another test installs a kit into a temporary global library,
        // whose files can be gone by the time this one reads them.
        for kit in bundled_kits() {
            assert!(!kit.pattern_ids.is_empty());
            for pid in &kit.pattern_ids {
                assert!(get_pattern(pid, Some("light")).is_ok(), "missing pattern {pid}");
                assert!(get_pattern(pid, Some("dark")).is_ok(), "missing dark pattern {pid}");
            }
        }
        assert_eq!(get_pattern("borderless editorial pricing", None).unwrap().id, "editorial-pricing");
        let kpi = get_pattern("dashboard sparkline kpi", Some("dark")).unwrap();
        assert_eq!(kpi.id, "openui-kpi-strip");
        assert_eq!(kpi.theme, "dark");
    }
}
