// SPDX-License-Identifier: AGPL-3.0-only
//! The Borderless editorial kit (D-235): five page sections that separate content with space,
//! hairlines and type instead of cards, for agents to reach for when a page would otherwise be
//! boxes. Newsreader for display and Geist for text, both bundled, so they render offline.
//! The sample product (Fieldwork, a tool for architecture practices) is invented: agents replace
//! every word.

use super::PatternDef;

pub(super) const EDITORIAL: &[PatternDef] = &[
    PatternDef {
        id: "editorial-hero",
        kit_id: "borderless-editorial",
        name: "Editorial hero",
        category: "marketing",
        summary: "A large serif headline with one italic phrase, a short lede, one button and one underlined link, release notes in a hairline list at the side and a row of facts under a rule. No boxes.",
        w: 1440.0,
        h: 760.0,
        tags: &["hero", "editorial", "borderless", "serif", "headline", "landing", "no cards"],
        light_html: include_str!("editorial/hero.light.html"),
        dark_html: include_str!("editorial/hero.dark.html"),
    },
    PatternDef {
        id: "editorial-features",
        kit_id: "borderless-editorial",
        name: "Editorial features",
        category: "marketing",
        summary: "Features as a ruled list instead of cards: a heading column at the left, and at the right each feature as a serif name and a line of text between hairlines.",
        w: 1440.0,
        h: 760.0,
        tags: &["features", "editorial", "borderless", "list", "hairline", "no cards", "benefits"],
        light_html: include_str!("editorial/features.light.html"),
        dark_html: include_str!("editorial/features.dark.html"),
    },
    PatternDef {
        id: "editorial-quote",
        kit_id: "borderless-editorial",
        name: "Editorial quote",
        category: "marketing",
        summary: "One large italic pull quote with hanging punctuation, and the person's name and role under a hairline. Replace the sample with a real quote or leave it out.",
        w: 1440.0,
        h: 470.0,
        tags: &["quote", "testimonial", "editorial", "borderless", "pull quote", "serif"],
        light_html: include_str!("editorial/quote.light.html"),
        dark_html: include_str!("editorial/quote.dark.html"),
    },
    PatternDef {
        id: "editorial-pricing",
        kit_id: "borderless-editorial",
        name: "Editorial pricing",
        category: "marketing",
        summary: "Plans as ruled rows instead of tier cards: name, who it is for, the price in large serif numerals and the action; the plan most people choose has the one solid button.",
        w: 1440.0,
        h: 760.0,
        tags: &["pricing", "plans", "editorial", "borderless", "table", "no cards", "tiers"],
        light_html: include_str!("editorial/pricing.light.html"),
        dark_html: include_str!("editorial/pricing.dark.html"),
    },
    PatternDef {
        id: "editorial-footer",
        kit_id: "borderless-editorial",
        name: "Editorial footer",
        category: "marketing",
        summary: "A closing serif line beside three columns of links, and the wordmark and colophon under a hairline.",
        w: 1440.0,
        h: 470.0,
        tags: &["footer", "editorial", "borderless", "links", "colophon", "serif"],
        light_html: include_str!("editorial/footer.light.html"),
        dark_html: include_str!("editorial/footer.dark.html"),
    },
];
