// SPDX-License-Identifier: AGPL-3.0-only
//! `list_fonts`: every family a frame can use by name, so an agent picks Beryl's bundled faces
//! instead of guessing at web fonts. Frames are sandboxed and offline: a Google Fonts `@import`
//! never loads; naming a family below is all it takes.

use serde_json::{Value, json};

/// The fonts bundled with the app (src/canvas/fonts.ts): family, category, weights, italic.
pub(crate) const BUNDLED: &[(&str, &str, &str, bool)] = &[
    ("Inter", "Sans", "100-900", true),
    ("Geist", "Sans", "100-900", false),
    ("Manrope", "Sans", "100-900", false),
    ("DM Sans", "Sans", "100-900", false),
    ("Plus Jakarta Sans", "Sans", "100-900", false),
    ("Instrument Sans", "Sans", "100-900", false),
    ("Onest", "Sans", "100-900", false),
    ("Hedvig Letters Sans", "Sans", "400", false),
    ("Cal Sans", "Display", "400", false),
    ("Space Grotesk", "Display", "100-900", false),
    ("Bricolage Grotesque", "Display", "100-900", false),
    ("Fraunces", "Serif", "100-900", true),
    ("Newsreader", "Serif", "100-900", true),
    ("Instrument Serif", "Serif", "400", true),
    ("Hedvig Letters Serif", "Serif", "400", false),
    ("Halant", "Serif", "400, 600", false),
    ("Geist Mono", "Mono", "100-900", false),
    ("JetBrains Mono", "Mono", "100-900", false),
];

/// Pairings that work, with what each suits.
const PAIRINGS: &[(&str, &str, &str)] = &[
    ("Editorial launch", "Instrument Serif (display, 32 px+) + Geist (text) + Geist Mono (numbers, code)", "release notes, posters, launches, developer tools"),
    ("Tools and dashboards", "Geist + Geist Mono", "apps, dashboards, developer tools"),
    ("Calm product", "Hedvig Letters Serif (display) + Geist (text)", "calm, editorial products"),
    ("Culture", "Instrument Serif (display) + Instrument Sans (text)", "fashion, culture, portfolios"),
    ("Bold SaaS", "Cal Sans (display) + Inter (text)", "SaaS marketing"),
    ("Reading", "Newsreader + Manrope", "reading, publishing, long text"),
    ("Warm serif", "Fraunces (display, italics) + Instrument Sans (text)", "food, craft, hospitality"),
    ("Playful", "Bricolage Grotesque + DM Sans", "consumer apps, playful brands"),
];

/// The catalogue: bundled, the user's library and the project's own, with pairings and the rules.
pub(crate) fn catalogue(library: Vec<(String, String, usize)>, project: Vec<(String, String)>) -> Value {
    let bundled: Vec<Value> = BUNDLED
        .iter()
        .map(|(f, c, w, i)| json!({"family": f, "category": c, "weights": w, "italic": i}))
        .collect();
    let library: Vec<Value> = library.into_iter().map(|(f, l, n)| json!({"family": f, "license": l, "faces": n})).collect();
    let project: Vec<Value> = project.into_iter().map(|(f, w)| json!({"family": f, "weights": w})).collect();
    let pairings: Vec<Value> = PAIRINGS.iter().map(|(n, p, u)| json!({"name": n, "fonts": p, "for": u})).collect();
    json!({
        "use": "Write font-family: 'Instrument Serif', serif (any family below) in a frame's CSS; it renders at once, offline, in the canvas and in every export. Never @import Google Fonts or link a font CDN: frames are sandboxed and offline. A family not listed needs upload_font with an open licence.",
        "bundled": bundled,
        "library": library,
        "project": project,
        "pairings": pairings,
        "rules": [
            "Two families at most; one is often enough.",
            "Single-weight display faces (Instrument Serif, Hedvig Letters, Cal Sans) only at 32 px and up.",
            "Inter at 400/600 everywhere is the default look of generated UI: prefer a face with character for the brief.",
        ],
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn matches_the_apps_font_list() {
        let ts = include_str!("../../../src/canvas/fonts.ts");
        let families: Vec<&str> = ts
            .split("family: '")
            .skip(1)
            .filter_map(|s| s.split('\'').next())
            .collect();
        for (f, ..) in super::BUNDLED {
            assert!(families.contains(f), "{f} is not in fonts.ts");
        }
        for f in &families {
            assert!(super::BUNDLED.iter().any(|(b, ..)| b == f), "{f} from fonts.ts is missing from list_fonts");
        }
    }

    #[test]
    fn warns_against_web_font_imports() {
        let c = super::catalogue(vec![("League Spartan".into(), "OFL-1.1".into(), 1)], vec![]);
        assert!(c["use"].as_str().unwrap().contains("Never @import"));
        assert_eq!(c["library"][0]["family"], "League Spartan");
        assert!(c["bundled"].as_array().unwrap().len() >= 18);
    }
}
