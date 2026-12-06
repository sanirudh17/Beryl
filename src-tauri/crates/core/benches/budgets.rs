// SPDX-License-Identifier: AGPL-3.0-only
//! BUILD §7 budgets at the engine boundary, on a 5,000-layer page with SQLite persistence:
//! - apply_ops of 20 ops, and insert_html of ~4 KB: p50 < 30 ms, p95 < 100 ms;
//! - reads (tree summary, get_html of a section): p50 < 15 ms, p95 < 50 ms.

use beryl_core::model::FrameBox;
use beryl_core::ops::{Entries, Op, OpsRequest, Position};
use beryl_core::project::Project;
use criterion::{Criterion, criterion_group, criterion_main};
use std::hint::black_box;

const CARD: &str = r#"<article class="flex flex-col gap-3 rounded-xl border border-zinc-200 bg-white p-6 shadow-sm"><header class="flex items-center justify-between"><h3 class="text-lg font-semibold">Starter plan</h3><span class="rounded-full bg-zinc-100 px-2 py-0.5 text-xs">Popular</span></header><p class="text-sm text-zinc-600">Everything you need to <strong>launch</strong> a small site.</p><ul class="flex flex-col gap-1 text-sm"><li>Unlimited pages</li><li>Custom domain</li><li>Analytics</li></ul><button class="rounded-lg bg-zinc-900 px-4 py-2 text-white">Choose</button></article>"#;

fn big_project() -> (tempfile::TempDir, Project, String, String, Vec<String>) {
    let tmp = tempfile::tempdir().unwrap();
    let mut p = Project::create(tmp.path(), "Bench").unwrap();
    let page = p.pages()[0].id.clone();
    let frame = p.create_frame(&page, "user:local", None, FrameBox { x: 0.0, y: 0.0, w: 1440.0, h: 20000.0 }).unwrap();
    let mut sections = Vec::new();
    // 50 sections × 10 cards × ~10 layers ≈ 5,000 layers.
    for _ in 0..50 {
        let html = format!("<section class=\"grid grid-cols-3 gap-6 p-12\">{}</section>", CARD.repeat(10));
        let r = p
            .apply_ops(&page, &OpsRequest { frame: frame.clone(), rev: None, ops: vec![Op::InsertHtml { parent: frame.clone(), html, position: Position::Last }], mutation_id: None }, "agent:a/turn:0")
            .unwrap();
        sections.push(r.created[0].clone());
    }
    let n = p.page(&page).unwrap().len();
    assert!(n >= 5000, "{n} layers");
    (tmp, p, page, frame, sections)
}

fn budgets(c: &mut Criterion) {
    let (_tmp, mut p, page, frame, sections) = big_project();
    let targets: Vec<String> = p.page(&page).unwrap().subtree(&sections[10]).into_iter().take(20).collect();
    let mut i = 0u32;
    c.bench_function("apply_ops 20 set_styles (5k layers)", |b| {
        b.iter(|| {
            i += 1;
            let ops = targets
                .iter()
                .map(|id| Op::SetStyles { id: id.clone(), styles: Entries(vec![("padding".into(), Some(format!("{}px", i % 40)))]) })
                .collect();
            black_box(p.apply_ops(&page, &OpsRequest { frame: frame.clone(), rev: None, ops, mutation_id: None }, "agent:a/turn:1").unwrap());
        })
    });
    let four_kb = CARD.repeat(9);
    assert!(four_kb.len() >= 4000, "{}", four_kb.len());
    c.bench_function("insert_html 4 KB (5k layers)", |b| {
        b.iter(|| {
            black_box(
                p.apply_ops(&page, &OpsRequest { frame: frame.clone(), rev: None, ops: vec![Op::InsertHtml { parent: sections[3].clone(), html: four_kb.clone(), position: Position::First }], mutation_id: None }, "agent:a/turn:2")
                    .unwrap(),
            );
        })
    });
    c.bench_function("tree summary depth 3 (5k layers)", |b| b.iter(|| black_box(p.tree(&page, &frame, 3).unwrap())));
    c.bench_function("get_html of a section", |b| b.iter(|| black_box(p.html(&page, &sections[20], true).unwrap())));
}

criterion_group! {
    name = benches;
    config = Criterion::default().sample_size(30).measurement_time(std::time::Duration::from_secs(4));
    targets = budgets
}
criterion_main!(benches);
