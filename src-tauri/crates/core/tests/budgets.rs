// SPDX-License-Identifier: AGPL-3.0-only
//! BUILD §7 budgets, checked before every release (`pnpm ci:release` runs
//! `cargo test --release -p beryl-core --test budgets`).
//! Debug builds skip it: unoptimized timings say nothing about the product.

use beryl_core::model::FrameBox;
use beryl_core::ops::{Entries, Op, OpsRequest, Position};
use beryl_core::project::Project;
use std::time::{Duration, Instant};

const CARD: &str = r#"<article class="flex flex-col gap-3 rounded-xl border border-zinc-200 bg-white p-6 shadow-sm"><header class="flex items-center justify-between"><h3 class="text-lg font-semibold">Starter plan</h3><span class="rounded-full bg-zinc-100 px-2 py-0.5 text-xs">Popular</span></header><p class="text-sm text-zinc-600">Everything you need to <strong>launch</strong> a small site.</p><ul class="flex flex-col gap-1 text-sm"><li>Unlimited pages</li><li>Custom domain</li><li>Analytics</li></ul><button class="rounded-lg bg-zinc-900 px-4 py-2 text-white">Choose</button></article>"#;

fn pct(mut v: Vec<Duration>, p: f64) -> Duration {
    v.sort();
    v[((v.len() as f64 - 1.0) * p).round() as usize]
}

fn check(name: &str, samples: Vec<Duration>, p50: u64, p95: u64) {
    let (a, b) = (pct(samples.clone(), 0.5), pct(samples, 0.95));
    println!("{name}: p50 {a:?}, p95 {b:?}");
    assert!(a < Duration::from_millis(p50), "{name}: p50 {a:?} ≥ {p50} ms");
    assert!(b < Duration::from_millis(p95), "{name}: p95 {b:?} ≥ {p95} ms");
}

#[test]
#[cfg_attr(debug_assertions, ignore = "budgets are measured in release builds")]
fn engine_meets_the_speed_budgets_on_a_5000_layer_page() {
    let tmp = tempfile::tempdir().unwrap();
    let mut p = Project::create(tmp.path(), "Budget").unwrap();
    let page = p.pages()[0].id.clone();
    let frame = p.create_frame(&page, "user:local", None, FrameBox { x: 0.0, y: 0.0, w: 1440.0, h: 20000.0 }).unwrap();
    let mut sections = Vec::new();
    for _ in 0..50 {
        let html = format!("<section class=\"grid grid-cols-3 gap-6 p-12\">{}</section>", CARD.repeat(10));
        let r = p.apply_ops(&page, &OpsRequest { frame: frame.clone(), rev: None, ops: vec![Op::InsertHtml { parent: frame.clone(), html, position: Position::Last }], mutation_id: None }, "agent:a/turn:0").unwrap();
        sections.push(r.created[0].clone());
    }
    assert!(p.page(&page).unwrap().len() >= 5000);
    let targets: Vec<String> = p.page(&page).unwrap().subtree(&sections[10]).into_iter().take(20).collect();

    let mut s = Vec::new();
    for i in 0..60 {
        let ops = targets.iter().map(|id| Op::SetStyles { id: id.clone(), styles: Entries(vec![("padding".into(), Some(format!("{i}px")))]) }).collect();
        let t = Instant::now();
        p.apply_ops(&page, &OpsRequest { frame: frame.clone(), rev: None, ops, mutation_id: None }, "agent:a/turn:1").unwrap();
        s.push(t.elapsed());
    }
    check("apply_ops ×20", s, 30, 100);

    let html = CARD.repeat(9);
    let mut s = Vec::new();
    for section in sections.iter().take(30) {
        let t = Instant::now();
        p.apply_ops(&page, &OpsRequest { frame: frame.clone(), rev: None, ops: vec![Op::InsertHtml { parent: section.clone(), html: html.clone(), position: Position::First }], mutation_id: None }, "agent:a/turn:2").unwrap();
        s.push(t.elapsed());
    }
    check("insert_html 4 KB", s, 30, 100);

    let mut s = Vec::new();
    for _ in 0..40 {
        let t = Instant::now();
        p.tree(&page, &frame, 3).unwrap();
        s.push(t.elapsed());
    }
    check("tree summary", s, 15, 50);

    let mut s = Vec::new();
    for i in 0..40 {
        let t = Instant::now();
        p.html(&page, &sections[i % 50], true).unwrap();
        s.push(t.elapsed());
    }
    check("get_html", s, 15, 50);
}
