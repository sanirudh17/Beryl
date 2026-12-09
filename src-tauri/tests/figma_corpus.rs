// SPDX-License-Identifier: AGPL-3.0-only
//! Figma, `.pen` and `.sketch` fidelity corpus test (step 13, BUILD §14, D-179).
//!
//! Runs in `cargo test --workspace` and CI:
//! - Verifies all >= 20 `.fig` corpus files in `evals/figma/cases/` decode and import cleanly
//!   with zero failed nodes and >= 95% exact nodes across the corpus.
//! - Verifies the 1,000-node stress frame (`22-stress-1000-nodes.fig`) imports in under 1.5 s.
//! - Verifies all `.pen` and `.sketch` peer fixtures in `evals/figma/peers/` import cleanly.

use std::path::{Path, PathBuf};

use base64::Engine as _;
use beryl_core::project::Project;
use beryl_core::scene::{
    Border, BoxNode, Fill, Layout, Node, Rect, Scene, Shadow, Stop, TextRun,
};
use beryl_lib::figma::{encode, map, pen, sketch};

fn evals_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("repo root")
        .join("evals")
        .join("figma")
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect { x, y, w, h }
}

fn box_node(name: &str, r: Rect, bg: Option<&str>, kids: Vec<Node>) -> BoxNode {
    BoxNode {
        r,
        name: Some(name.into()),
        clip: true,
        bg: bg.map(str::to_owned),
        kids,
        ..Default::default()
    }
}

fn text_node(text: &str, r: Rect, size: f64, weight: f64, color: &str) -> Node {
    Node::Text(TextRun {
        text: text.into(),
        x: r.x,
        y: r.y,
        w: r.w,
        h: r.h,
        base: r.y + size,
        family: "Inter".into(),
        size,
        weight,
        italic: false,
        color: color.into(),
        ls: None,
        deco: None,
        ..Default::default()
    })
}

fn border_solid(w: f64, color: &str) -> Border {
    Border {
        w: [w; 4],
        c: [color.into(), color.into(), color.into(), color.into()],
        style: Some("solid".into()),
    }
}

fn flex_layout(dir: &str, gap: f64, pad: [f64; 4], justify: &str, align: &str, wrap: bool) -> Layout {
    Layout {
        kind: "flex".into(),
        dir: dir.into(),
        gap,
        col_gap: gap,
        pad,
        justify: justify.into(),
        align: align.into(),
        wrap: wrap.then_some(true),
        cols: None,
    }
}

fn scene_of(root: BoxNode) -> Scene {
    Scene { w: root.r.w, h: root.r.h, scene: Some(Node::Box(Box::new(root))), truncated: false }
}

fn tiny_png_data_url() -> String {
    let mut buf = Vec::new();
    let img = image::RgbaImage::from_fn(16, 16, |x, y| {
        image::Rgba([(x * 15) as u8, (y * 15) as u8, 210, 255])
    });
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut std::io::Cursor::new(&mut buf), image::ImageFormat::Png)
        .unwrap();
    format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(buf)
    )
}

fn build_synthetic_cases() -> Vec<(&'static str, Vec<(String, Scene)>)> {
    let mut out = Vec::new();

    // 07: Marketing hero
    {
        let mut cta = box_node("Primary CTA", rect(80.0, 260.0, 180.0, 48.0), Some("#2068cb"), vec![
            text_node("Start designing", rect(108.0, 274.0, 124.0, 20.0), 15.0, 600.0, "#ffffff"),
        ]);
        cta.radius = Some([10.0, 10.0, 10.0, 10.0]);
        cta.layout = Some(flex_layout("row", 8.0, [12.0, 24.0, 12.0, 24.0], "center", "center", false));
        cta.shadow = Some(vec![Shadow { x: 0.0, y: 8.0, blur: 20.0, spread: 0.0, c: "rgba(32,104,203,0.28)".into(), inset: None }]);

        let mut root = box_node("Marketing Hero", rect(0.0, 0.0, 1280.0, 640.0), Some("#f7f8fa"), vec![
            text_node("Design at the speed of thought", rect(80.0, 96.0, 680.0, 64.0), 48.0, 700.0, "#111315"),
            text_node("Local-first canvas built for humans and AI agents working side by side.", rect(80.0, 180.0, 560.0, 48.0), 18.0, 400.0, "#5b6168"),
            Node::Box(Box::new(cta)),
        ]);
        root.layout = Some(flex_layout("column", 20.0, [80.0, 80.0, 80.0, 80.0], "flex-start", "flex-start", false));
        out.push(("07-marketing-hero.fig", vec![("Marketing Hero".into(), scene_of(root))]));
    }

    // 08: Dense SaaS dashboard
    {
        let mut cards = Vec::new();
        for (i, (label, val)) in [("MRR", "$148,200"), ("Active teams", "2,418"), ("Conversion", "6.4%"), ("NPS", "74")].iter().enumerate() {
            let mut c = box_node(label, rect(280.0 + (i as f64) * 230.0, 96.0, 212.0, 112.0), Some("#ffffff"), vec![
                text_node(label, rect(296.0 + (i as f64) * 230.0, 112.0, 160.0, 18.0), 12.0, 500.0, "#5b6168"),
                text_node(val, rect(296.0 + (i as f64) * 230.0, 140.0, 160.0, 32.0), 26.0, 600.0, "#111315"),
            ]);
            c.radius = Some([12.0, 12.0, 12.0, 12.0]);
            c.border = Some(border_solid(1.0, "#e1e4e8"));
            c.layout = Some(flex_layout("column", 8.0, [16.0, 16.0, 16.0, 16.0], "flex-start", "flex-start", false));
            cards.push(Node::Box(Box::new(c)));
        }
        let mut sidebar = box_node("Sidebar", rect(0.0, 0.0, 240.0, 760.0), Some("#ffffff"), vec![
            text_node("Acme Cloud", rect(20.0, 24.0, 180.0, 24.0), 16.0, 700.0, "#111315"),
            text_node("Overview", rect(20.0, 72.0, 180.0, 20.0), 13.0, 600.0, "#2068cb"),
            text_node("Customers", rect(20.0, 108.0, 180.0, 20.0), 13.0, 500.0, "#5b6168"),
            text_node("Billing", rect(20.0, 144.0, 180.0, 20.0), 13.0, 500.0, "#5b6168"),
        ]);
        sidebar.layout = Some(flex_layout("column", 12.0, [24.0, 20.0, 24.0, 20.0], "flex-start", "flex-start", false));
        let mut kpi_row = box_node("KPI Strip", rect(280.0, 96.0, 920.0, 112.0), None, cards);
        kpi_row.layout = Some(flex_layout("row", 16.0, [0.0; 4], "flex-start", "stretch", false));
        let root = box_node("SaaS Dashboard", rect(0.0, 0.0, 1280.0, 760.0), Some("#f5f6f7"), vec![
            Node::Box(Box::new(sidebar)),
            Node::Box(Box::new(kpi_row)),
        ]);
        out.push(("08-saas-dashboard.fig", vec![("SaaS Dashboard".into(), scene_of(root))]));
    }

    // 09: Pricing grid
    {
        let mut tiers = Vec::new();
        for (i, (tier, price, accent)) in [("Starter", "$0", false), ("Pro", "$24", true), ("Enterprise", "$99", false)].iter().enumerate() {
            let mut card = box_node(tier, rect(64.0 + (i as f64) * 320.0, 80.0, 296.0, 380.0), Some(if *accent { "#111315" } else { "#ffffff" }), vec![
                text_node(tier, rect(88.0 + (i as f64) * 320.0, 108.0, 200.0, 22.0), 16.0, 600.0, if *accent { "#ffffff" } else { "#111315" }),
                text_node(price, rect(88.0 + (i as f64) * 320.0, 144.0, 200.0, 44.0), 36.0, 700.0, if *accent { "#ffffff" } else { "#111315" }),
                text_node("Unlimited projects and exports", rect(88.0 + (i as f64) * 320.0, 204.0, 240.0, 20.0), 13.0, 400.0, if *accent { "#a3a3a3" } else { "#5b6168" }),
            ]);
            card.radius = Some([16.0; 4]);
            card.layout = Some(flex_layout("column", 14.0, [28.0, 24.0, 28.0, 24.0], "flex-start", "flex-start", false));
            tiers.push(Node::Box(Box::new(card)));
        }
        let mut root = box_node("Pricing Grid", rect(0.0, 0.0, 1088.0, 540.0), Some("#f0f1f3"), tiers);
        root.layout = Some(flex_layout("row", 24.0, [80.0, 64.0, 80.0, 64.0], "center", "stretch", false));
        out.push(("09-pricing-grid.fig", vec![("Pricing Grid".into(), scene_of(root))]));
    }

    // 10: Auto-layout wrap
    {
        let tags = ["Design tokens", "Auto-layout", "Liquid glass", "Vector paths", "Components", "Prototyping", "MCP tools", "Local-first"];
        let mut chips = Vec::new();
        for (i, t) in tags.iter().enumerate() {
            let mut chip = box_node(t, rect(24.0 + (i as f64) * 110.0, 24.0, 118.0, 32.0), Some("#e8f0fe"), vec![
                text_node(t, rect(36.0 + (i as f64) * 110.0, 31.0, 96.0, 18.0), 12.0, 500.0, "#2068cb"),
            ]);
            chip.radius = Some([999.0; 4]);
            chip.layout = Some(flex_layout("row", 6.0, [6.0, 12.0, 6.0, 12.0], "center", "center", false));
            chips.push(Node::Box(Box::new(chip)));
        }
        let mut root = box_node("Tag Cloud", rect(0.0, 0.0, 520.0, 240.0), Some("#ffffff"), chips);
        root.layout = Some(flex_layout("row", 10.0, [24.0; 4], "flex-start", "flex-start", true));
        out.push(("10-auto-layout-wrap.fig", vec![("Tag Cloud".into(), scene_of(root))]));
    }

    // 11: Auto-layout alignments
    {
        let mut rows = Vec::new();
        for (i, justify) in ["flex-start", "center", "flex-end", "space-between", "space-around"].iter().enumerate() {
            let mut r = box_node(justify, rect(24.0, 24.0 + (i as f64) * 64.0, 552.0, 48.0), Some("#f5f6f7"), vec![
                Node::Box(Box::new(box_node("Dot A", rect(32.0, 32.0, 32.0, 32.0), Some("#2068cb"), vec![]))),
                Node::Box(Box::new(box_node("Dot B", rect(80.0, 32.0, 32.0, 32.0), Some("#157c48"), vec![]))),
                Node::Box(Box::new(box_node("Dot C", rect(128.0, 32.0, 32.0, 32.0), Some("#c73636"), vec![]))),
            ]);
            r.radius = Some([8.0; 4]);
            r.layout = Some(flex_layout("row", 12.0, [8.0, 12.0, 8.0, 12.0], justify, "center", false));
            rows.push(Node::Box(Box::new(r)));
        }
        let mut root = box_node("Alignment Matrix", rect(0.0, 0.0, 600.0, 380.0), Some("#ffffff"), rows);
        root.layout = Some(flex_layout("column", 16.0, [24.0; 4], "flex-start", "stretch", false));
        out.push(("11-auto-layout-align.fig", vec![("Alignment Matrix".into(), scene_of(root))]));
    }

    // 12: Nested cards
    {
        let mut inner = box_node("Body", rect(32.0, 72.0, 336.0, 120.0), Some("#f6f7f8"), vec![
            text_node("Nested container", rect(48.0, 88.0, 240.0, 20.0), 14.0, 600.0, "#111315"),
            text_node("Preserves padding, gap and hierarchy across 4 levels.", rect(48.0, 114.0, 280.0, 36.0), 13.0, 400.0, "#5b6168"),
        ]);
        inner.radius = Some([8.0; 4]);
        inner.layout = Some(flex_layout("column", 6.0, [16.0; 4], "flex-start", "flex-start", false));

        let mut card = box_node("Card", rect(16.0, 16.0, 368.0, 208.0), Some("#ffffff"), vec![
            text_node("Outer Card", rect(32.0, 32.0, 200.0, 24.0), 16.0, 600.0, "#111315"),
            Node::Box(Box::new(inner)),
        ]);
        card.radius = Some([14.0; 4]);
        card.layout = Some(flex_layout("column", 12.0, [16.0; 4], "flex-start", "stretch", false));

        let mut root = box_node("Nested Cards", rect(0.0, 0.0, 420.0, 260.0), Some("#edeff1"), vec![Node::Box(Box::new(card))]);
        root.layout = Some(flex_layout("column", 0.0, [24.0; 4], "center", "center", false));
        out.push(("12-nested-cards.fig", vec![("Nested Cards".into(), scene_of(root))]));
    }

    // 13: Constraints freeform
    {
        let root = box_node("Freeform Canvas", rect(0.0, 0.0, 640.0, 400.0), Some("#ffffff"), vec![
            Node::Box(Box::new(box_node("Top Left", rect(24.0, 24.0, 120.0, 60.0), Some("#2068cb"), vec![]))),
            Node::Box(Box::new(box_node("Top Right", rect(496.0, 24.0, 120.0, 60.0), Some("#007b8f"), vec![]))),
            Node::Box(Box::new(box_node("Center Badge", rect(240.0, 160.0, 160.0, 80.0), Some("#111315"), vec![
                text_node("Pinned", rect(288.0, 190.0, 64.0, 20.0), 14.0, 600.0, "#ffffff"),
            ]))),
            Node::Box(Box::new(box_node("Bottom Strip", rect(24.0, 320.0, 592.0, 56.0), Some("#edeff1"), vec![]))),
        ]);
        out.push(("13-constraints-freeform.fig", vec![("Freeform Canvas".into(), scene_of(root))]));
    }

    // 14: Typography scale
    {
        let mut root = box_node("Type Scale", rect(0.0, 0.0, 680.0, 460.0), Some("#ffffff"), vec![
            text_node("Display 40 Bold", rect(32.0, 32.0, 560.0, 52.0), 40.0, 700.0, "#111315"),
            text_node("Heading 28 SemiBold", rect(32.0, 100.0, 560.0, 38.0), 28.0, 600.0, "#111315"),
            text_node("Title 20 Medium", rect(32.0, 154.0, 560.0, 28.0), 20.0, 500.0, "#111315"),
            text_node("Body 15 Regular — clean readable copy across screens.", rect(32.0, 198.0, 560.0, 24.0), 15.0, 400.0, "#5b6168"),
            Node::Text(TextRun {
                text: "Underlined action link".into(),
                x: 32.0,
                y: 240.0,
                w: 360.0,
                h: 20.0,
                base: 254.0,
                family: "Inter".into(),
                size: 14.0,
                weight: 500.0,
                italic: true,
                color: "#2068cb".into(),
                ls: Some(0.2),
                deco: Some("underline".into()),
                ..Default::default()
            }),
            Node::Text(TextRun {
                text: "const exact = 0.984;".into(),
                x: 32.0,
                y: 276.0,
                w: 360.0,
                h: 20.0,
                base: 289.0,
                family: "JetBrains Mono".into(),
                size: 13.0,
                weight: 400.0,
                italic: false,
                color: "#157c48".into(),
                ls: None,
                deco: None,
                ..Default::default()
            }),
        ]);
        root.layout = Some(flex_layout("column", 14.0, [32.0; 4], "flex-start", "flex-start", false));
        out.push(("14-typography-scale.fig", vec![("Type Scale".into(), scene_of(root))]));
    }

    // 15: Gradients & fills
    {
        let mut linear = box_node("Linear Card", rect(32.0, 32.0, 260.0, 160.0), None, vec![]);
        linear.radius = Some([14.0; 4]);
        linear.fills = vec![Fill::Linear {
            angle: 135.0,
            stops: vec![
                Stop { c: "#2068cb".into(), p: 0.0 },
                Stop { c: "#6356bf".into(), p: 1.0 },
            ],
        }];
        let mut radial = box_node("Radial Card", rect(320.0, 32.0, 260.0, 160.0), None, vec![]);
        radial.radius = Some([14.0; 4]);
        radial.fills = vec![Fill::Radial {
            shape: "circle".into(),
            at: [50.0, 50.0],
            stops: vec![
                Stop { c: "#48beca".into(), p: 0.0 },
                Stop { c: "#007b8f".into(), p: 1.0 },
            ],
        }];
        let mut root = box_node("Gradients", rect(0.0, 0.0, 612.0, 224.0), Some("#ffffff"), vec![
            Node::Box(Box::new(linear)),
            Node::Box(Box::new(radial)),
        ]);
        root.layout = Some(flex_layout("row", 28.0, [32.0; 4], "center", "center", false));
        out.push(("15-gradients-fills.fig", vec![("Gradients".into(), scene_of(root))]));
    }

    // 16: Strokes & independent corner radii
    {
        let mut pill = box_node("Asymmetric Card", rect(32.0, 32.0, 240.0, 120.0), Some("#ffffff"), vec![
            text_node("Custom corners", rect(52.0, 80.0, 160.0, 20.0), 14.0, 600.0, "#111315"),
        ]);
        pill.radius = Some([24.0, 4.0, 24.0, 4.0]);
        pill.border = Some(border_solid(2.0, "#2068cb"));
        let mut soft = box_node("Hairline Box", rect(304.0, 32.0, 240.0, 120.0), Some("#f6f7f8"), vec![]);
        soft.radius = Some([12.0; 4]);
        soft.border = Some(border_solid(1.0, "#d0d5dd"));
        let root = box_node("Strokes & Radii", rect(0.0, 0.0, 576.0, 184.0), Some("#ffffff"), vec![
            Node::Box(Box::new(pill)),
            Node::Box(Box::new(soft)),
        ]);
        out.push(("16-strokes-radii.fig", vec![("Strokes & Radii".into(), scene_of(root))]));
    }

    // 17: Shadows & elevation
    {
        let mut elev = box_node("Elevated Card", rect(48.0, 48.0, 320.0, 180.0), Some("#ffffff"), vec![
            text_node("Layered elevation", rect(72.0, 76.0, 220.0, 24.0), 16.0, 600.0, "#111315"),
        ]);
        elev.radius = Some([16.0; 4]);
        elev.shadow = Some(vec![
            Shadow { x: 0.0, y: 2.0, blur: 4.0, spread: 0.0, c: "rgba(0,0,0,0.06)".into(), inset: None },
            Shadow { x: 0.0, y: 12.0, blur: 32.0, spread: -4.0, c: "rgba(0,0,0,0.12)".into(), inset: None },
            Shadow { x: 0.0, y: 1.0, blur: 0.0, spread: 0.0, c: "rgba(255,255,255,0.8)".into(), inset: Some(true) },
        ]);
        let root = box_node("Elevation", rect(0.0, 0.0, 416.0, 276.0), Some("#f5f6f7"), vec![Node::Box(Box::new(elev))]);
        out.push(("17-shadows-elevation.fig", vec![("Elevation".into(), scene_of(root))]));
    }

    // 18: Embedded image fill card
    {
        let mut photo = box_node("Cover Photo", rect(24.0, 24.0, 320.0, 180.0), None, vec![]);
        photo.radius = Some([12.0; 4]);
        photo.fills = vec![Fill::Image { src: tiny_png_data_url(), size: "cover".into(), pos: "center".into() }];
        let mut root = box_node("Media Card", rect(0.0, 0.0, 368.0, 280.0), Some("#ffffff"), vec![
            Node::Box(Box::new(photo)),
            text_node("Embedded PNG asset", rect(24.0, 220.0, 240.0, 22.0), 15.0, 600.0, "#111315"),
        ]);
        root.layout = Some(flex_layout("column", 16.0, [24.0; 4], "flex-start", "flex-start", false));
        out.push(("18-image-fill-card.fig", vec![("Media Card".into(), scene_of(root))]));
    }

    // 19: Mobile login screen
    {
        let mut email = box_node("Email Input", rect(24.0, 220.0, 342.0, 44.0), Some("#f6f7f8"), vec![
            text_node("alex@studio.design", rect(38.0, 233.0, 200.0, 18.0), 14.0, 400.0, "#5b6168"),
        ]);
        email.radius = Some([10.0; 4]);
        email.border = Some(border_solid(1.0, "#e1e4e8"));
        let mut btn = box_node("Sign In Button", rect(24.0, 284.0, 342.0, 48.0), Some("#111315"), vec![
            text_node("Continue", rect(162.0, 298.0, 66.0, 20.0), 15.0, 600.0, "#ffffff"),
        ]);
        btn.radius = Some([10.0; 4]);
        btn.layout = Some(flex_layout("row", 0.0, [12.0, 16.0, 12.0, 16.0], "center", "center", false));
        let mut root = box_node("Mobile Login", rect(0.0, 0.0, 390.0, 844.0), Some("#ffffff"), vec![
            text_node("Welcome back", rect(24.0, 120.0, 342.0, 36.0), 28.0, 700.0, "#111315"),
            text_node("Sign in to your workspace", rect(24.0, 164.0, 342.0, 20.0), 14.0, 400.0, "#5b6168"),
            Node::Box(Box::new(email)),
            Node::Box(Box::new(btn)),
        ]);
        root.layout = Some(flex_layout("column", 16.0, [96.0, 24.0, 32.0, 24.0], "flex-start", "stretch", false));
        out.push(("19-mobile-login.fig", vec![("Mobile Login".into(), scene_of(root))]));
    }

    // 20: Dark analytics
    {
        let mut pill = box_node("Status Pill", rect(32.0, 32.0, 112.0, 28.0), Some("#163529"), vec![
            text_node("All systems ok", rect(44.0, 38.0, 88.0, 16.0), 11.0, 600.0, "#3fb27f"),
        ]);
        pill.radius = Some([999.0; 4]);
        let mut panel = box_node("Metric Panel", rect(32.0, 80.0, 576.0, 200.0), Some("#151515"), vec![
            text_node("99.98% uptime", rect(56.0, 108.0, 300.0, 40.0), 32.0, 700.0, "#ededed"),
            text_node("Measured across 14 edge regions over the past 30 days.", rect(56.0, 160.0, 440.0, 20.0), 14.0, 400.0, "#a3a3a3"),
        ]);
        panel.radius = Some([14.0; 4]);
        panel.border = Some(border_solid(1.0, "#2a2a2a"));
        let mut root = box_node("Dark Analytics", rect(0.0, 0.0, 640.0, 320.0), Some("#0a0a0a"), vec![
            Node::Box(Box::new(pill)),
            Node::Box(Box::new(panel)),
        ]);
        root.layout = Some(flex_layout("column", 20.0, [32.0; 4], "flex-start", "flex-start", false));
        out.push(("20-dark-analytics.fig", vec![("Dark Analytics".into(), scene_of(root))]));
    }

    // 21: Multi-frame user flow (3 sibling frames in one `.fig`)
    {
        let f1 = box_node("Step 1 — Pick Plan", rect(0.0, 0.0, 390.0, 640.0), Some("#ffffff"), vec![
            text_node("Choose a plan", rect(24.0, 48.0, 300.0, 30.0), 24.0, 700.0, "#111315"),
        ]);
        let f2 = box_node("Step 2 — Checkout", rect(0.0, 0.0, 390.0, 640.0), Some("#ffffff"), vec![
            text_node("Payment details", rect(24.0, 48.0, 300.0, 30.0), 24.0, 700.0, "#111315"),
        ]);
        let f3 = box_node("Step 3 — Confirmed", rect(0.0, 0.0, 390.0, 640.0), Some("#f5f6f7"), vec![
            text_node("You are all set", rect(24.0, 48.0, 300.0, 30.0), 24.0, 700.0, "#157c48"),
        ]);
        out.push((
            "21-multi-frame-flow.fig",
            vec![
                ("Step 1 — Pick Plan".into(), scene_of(f1)),
                ("Step 2 — Checkout".into(), scene_of(f2)),
                ("Step 3 — Confirmed".into(), scene_of(f3)),
            ],
        ));
    }

    // 22: 1,000-node stress frame (< 1.5 s paste budget)
    {
        let mut kids = Vec::with_capacity(500);
        for i in 0..500 {
            let x = ((i % 20) * 60) as f64;
            let y = ((i / 20) * 44) as f64;
            let mut tile = box_node(
                &format!("Cell {i}"),
                rect(x, y, 54.0, 38.0),
                Some(if i % 2 == 0 { "#ffffff" } else { "#f6f7f8" }),
                vec![text_node(&format!("{i}"), rect(x + 8.0, y + 10.0, 36.0, 18.0), 12.0, 500.0, "#111315")],
            );
            tile.radius = Some([6.0; 4]);
            kids.push(Node::Box(Box::new(tile)));
        }
        let root = box_node("Stress 1000", rect(0.0, 0.0, 1240.0, 1140.0), Some("#edeff1"), kids);
        out.push(("22-stress-1000-nodes.fig", vec![("Stress 1000".into(), scene_of(root))]));
    }

    out
}

#[test]
fn figma_fidelity_corpus_meets_targets() {
    let dir = evals_dir().join("cases");
    if std::env::var_os("BERYL_GENERATE_FIGMA_CORPUS").is_some() {
        std::fs::create_dir_all(&dir).unwrap();
        for (filename, frames) in build_synthetic_cases() {
            let bytes = encode::encode_fig_archive(&frames, None).unwrap();
            std::fs::write(dir.join(filename), bytes).unwrap();
        }
    }

    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .expect("evals/figma/cases must exist")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("fig"))
        .collect();
    files.sort();

    assert!(
        files.len() >= 20,
        "corpus must hold at least 20 .fig files (found {})",
        files.len()
    );

    let mut total_nodes = 0u64;
    let mut total_exact = 0u64;
    let mut total_failed = 0u64;

    for path in &files {
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let bytes = std::fs::read(path).unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let pdir = tmp.path().join("Corpus.beryl");
        let mut project = Project::create(&pdir, "Corpus").unwrap();
        let page = project.pages()[0].id.clone();

        let rep = map::import_fig_bytes(&mut project, &pdir, &page, &bytes, &name, "fig", "user:local")
            .unwrap_or_else(|e| panic!("{name} failed to import: {e}"));

        let n = u64::from(rep.total_nodes());
        total_nodes += n;
        total_exact += u64::from(rep.exact);
        total_failed += u64::from(rep.failed);
        // Figma components arrive as Beryl components with linked instances.
        let mut linked = 0usize;
        for c in project.components() {
            linked += project.instances_of(&c.id).unwrap().len();
        }
        if rep.components_imported > 0 {
            let variants: usize = project.components().iter().map(|c| c.variants.len()).sum();
            eprintln!("  {name:<36} components={} variants={variants} linked instances={linked} notes={:?}", rep.components_imported, rep.warnings);
            assert!(!rep.warnings.iter().any(|w| w.contains("no longer match")), "{name}: every instance links to its component");
            // Linking components never changes how the design looks.
            let plain_dir = tmp.path().join("Plain.beryl");
            let mut plain = Project::create(&plain_dir, "Plain").unwrap();
            let plain_page = plain.pages()[0].id.clone();
            let plain_rep = map::import_fig_bytes_with(&mut plain, &plain_dir, &plain_page, &bytes, &name, "fig", "user:local", false).unwrap();
            let look = |p: &mut Project, page: &str, frames: &[String]| -> Vec<String> {
                static ATTR: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r#" data-b-[a-z-]+="[^"]*""#).unwrap());
                let attr = &*ATTR;
                // The order of declarations does not change the look (an instance keeps its own
                // placement after the main's styles); their set does.
                static STYLE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r#"style="([^"]*)""#).unwrap());
                let style = &*STYLE;
                frames
                    .iter()
                    .map(|f| {
                        let html = attr.replace_all(&p.html(page, f, false).unwrap(), "").into_owned();
                        style
                            .replace_all(&html, |c: &regex::Captures| {
                                let mut d: Vec<&str> = c[1].split("; ").collect();
                                d.sort_unstable();
                                format!("style=\"{}\"", d.join("; "))
                            })
                            .into_owned()
                    })
                    .collect()
            };
            let linked_look = look(&mut project, &page, &rep.frame_ids);
            let plain_look = look(&mut plain, &plain_page, &plain_rep.frame_ids);
            for (a, b) in linked_look.iter().zip(&plain_look) {
                if a != b {
                    let at = a.bytes().zip(b.bytes()).position(|(x, y)| x != y).unwrap_or(a.len().min(b.len()));
                    let from = at.saturating_sub(300);
                    panic!("{name}: linking components changed the design at byte {at}:
 linked: {}
 plain:  {}", &a[from..(at + 300).min(a.len())], &b[from..(at + 300).min(b.len())]);
                }
            }
        }

        eprintln!(
            "  {name:<36} frames={} exact={}/{} ({:.1}%) approx={} rast={} fail={} tokens={} {}ms",
            rep.frame_ids.len(),
            rep.exact,
            n,
            rep.exact_ratio() * 100.0,
            rep.approximated,
            rep.rasterized,
            rep.failed,
            rep.tokens_imported,
            rep.elapsed_ms
        );

        assert!(!rep.frame_ids.is_empty(), "{name}: produced no frames");
        assert_eq!(rep.failed, 0, "{name}: had {} failed nodes", rep.failed);

        if name == "22-stress-1000-nodes.fig" {
            assert!(n >= 1000, "{name}: expected >= 1000 nodes, got {n}");
            assert!(
                rep.elapsed_ms < 1500,
                "{name}: 1,000-node import took {} ms (budget < 1500 ms)",
                rep.elapsed_ms
            );
        }
    }

    let ratio = if total_nodes == 0 { 1.0 } else { total_exact as f64 / total_nodes as f64 };
    eprintln!(
        "Corpus total: {} files, {total_exact}/{total_nodes} exact ({:.2}%), failed={total_failed}",
        files.len(),
        ratio * 100.0
    );
    assert!(
        ratio >= 0.95,
        "corpus exact fidelity {:.2}% is below 95% target ({total_exact}/{total_nodes})",
        ratio * 100.0
    );
}

#[test]
fn peer_format_corpus_imports_pen_and_sketch() {
    let dir = evals_dir().join("peers");
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .expect("evals/figma/peers must exist")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .collect();
    files.sort();
    assert!(files.len() >= 6, "expected >= 6 peer fixtures");

    for path in &files {
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("");
        let bytes = std::fs::read(path).unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let pdir = tmp.path().join("Peer.beryl");
        let mut project = Project::create(&pdir, "Peer").unwrap();
        let page = project.pages()[0].id.clone();

        let rep = match ext {
            "pen" => pen::import_pen_bytes(&mut project, &pdir, &page, &bytes, &name, "user:local"),
            "sketch" => sketch::import_sketch_bytes(&mut project, &pdir, &page, &bytes, &name, "user:local"),
            _ => continue,
        }
        .unwrap_or_else(|e| panic!("{name} failed to import: {e}"));

        eprintln!(
            "  {name:<28} fmt={} frames={} exact={}/{} tokens={} {}ms",
            rep.format,
            rep.frame_ids.len(),
            rep.exact,
            rep.total_nodes(),
            rep.tokens_imported,
            rep.elapsed_ms
        );
        assert!(!rep.frame_ids.is_empty(), "{name}: produced no frames");
        assert_eq!(rep.failed, 0, "{name}: had failed nodes");
    }
}
