// SPDX-License-Identifier: AGPL-3.0-only
//! The skill index and `pick_skills` (D-196): every bundled design skill with when to use it, and
//! a quick, deterministic match from an agent's own description of its task to the 2-4 guide
//! topics worth reading before the first write.

/// One bundled skill: the guide topic that holds it, and the words that call for it.
pub struct Skill {
    pub topic: &'static str,
    pub name: &'static str,
    pub when: &'static str,
    /// Phrases (one or more words) that, found in a task, mean this skill applies.
    pub triggers: &'static [&'static str],
}

pub const SKILLS: &[Skill] = &[
    Skill { topic: "logo", name: "Logo design", when: "any logo, wordmark, monogram, brand mark, app icon or favicon", triggers: &["logo", "wordmark", "monogram", "brand mark", "app icon", "favicon", "icon", "lettermark", "emblem", "identity"] },
    Skill { topic: "extract-taste", name: "Extract taste", when: "building in the style of a site, picture or existing app; staying faithful to real app screenshots", triggers: &["in the style of", "style of", "extract", "study", "capture the look", "inspired by", "reference", "look like", "looks like", "feel like", "same vibe", "taste", "mockup", "existing app", "faithful", "screenshot", "screenshots", "match the app"] },
    Skill { topic: "find-references", name: "Find references", when: "gathering visual references, inspiration or a moodboard for an image, a site or a brief, across fields, each linked to its source", triggers: &["find references", "references for", "inspiration", "moodboard", "mood board", "more like this", "visual references", "reference board"] },
    Skill { topic: "impeccable", name: "Impeccable", when: "shaping, refining or reviewing any interface; the default design skill", triggers: &["redesign", "design", "refine", "critique", "audit", "improve", "bolder", "quieter", "distill", "harden", "onboarding", "empty state", "hero", "screen", "page"] },
    Skill { topic: "taste", name: "Taste skill", when: "company and product websites that must not look templated", triggers: &["website", "landing page", "landing", "marketing site", "company site", "homepage", "saas", "startup", "portfolio", "templated", "generic", "ai-made"] },
    Skill { topic: "frontend-design", name: "Frontend design", when: "a distinctive aesthetic direction for a new interface", triggers: &["aesthetic", "distinctive", "bold look", "art direction", "visual direction", "creative"] },
    Skill { topic: "ui-ux-pro-max", name: "UI UX Pro Max", when: "choosing a style, palette, font pairing or product pattern (with search_design_data)", triggers: &["palette", "font pairing", "fonts", "colour scheme", "color scheme", "style", "product type", "chart type"] },
    Skill { topic: "website", name: "Websites", when: "a website, portfolio, landing or product page", triggers: &["website", "landing page", "portfolio", "product page", "homepage", "pricing page", "blog", "site"] },
    Skill { topic: "web-interface", name: "Web interface guidelines (Vercel)", when: "anything that ships to the web: targets, focus, forms, copy, details", triggers: &["web app", "form", "forms", "focus", "keyboard", "accessible", "website", "pricing page", "checkout", "signup", "sign up", "login"] },
    Skill { topic: "web", name: "Web platform", when: "responsive layout, accessibility, forms and type on the web", triggers: &["responsive", "breakpoint", "web", "accessibility", "wcag"] },
    Skill { topic: "android", name: "Android and Material 3", when: "an Android app or Material 3 design", triggers: &["android", "material 3", "material design", "material you", "pixel"] },
    Skill { topic: "ios", name: "iOS", when: "an iPhone or iPad app", triggers: &["ios", "iphone", "ipad", "swiftui", "app store"] },
    Skill { topic: "macos", name: "macOS", when: "a Mac app", triggers: &["macos", "mac app", "mac os", "menu bar app"] },
    Skill { topic: "windows", name: "Windows", when: "a Windows app (Fluent)", triggers: &["windows app", "fluent", "winui", "windows 11"] },
    Skill { topic: "dashboards", name: "Dashboards", when: "dashboards, tables, charts and admin screens", triggers: &["dashboard", "analytics", "chart", "table", "admin", "metrics", "kpi", "data"] },
    Skill { topic: "materials", name: "Materials and glass", when: "glass, frosted or translucent surfaces", triggers: &["glass", "frosted", "translucent", "blur", "liquid glass", "material"] },
    Skill { topic: "solid-glass", name: "Solid Glass", when: "the Solid Glass material and kit for AI apps", triggers: &["solid glass", "smoked glass", "agent app", "chat app"] },
    Skill { topic: "ui-libraries", name: "UI libraries", when: "shadcn/ui, Magic UI, Motion Primitives, Cult UI, React Bits, Aceternity and others: which one, and how it reaches the canvas or the repo", triggers: &["shadcn", "magic ui", "magicui", "motion primitives", "cult ui", "react bits", "reactbits", "animate ui", "aceternity", "21st", "libraries.dev", "affectui", "component library", "ui library", "border beam", "marquee", "shimmer", "spotlight", "effect", "effects"] },
    Skill { topic: "bklit/design", name: "Chart design (Bklit UI)", when: "how a chart should look: bars, areas, patterns, fades, palettes, loading states, matching the app", triggers: &["chart", "charts", "graph", "data viz", "visualization", "visualisation", "sparkline", "kpi", "stat card", "bar chart", "line chart", "area chart", "donut", "pie chart", "heatmap", "gauge", "funnel", "sankey", "radar", "bklit"] },
    Skill { topic: "bklit/ui", name: "Charts in code (Bklit UI)", when: "building Bklit charts in a linked repo: install, compose, theme, animate", triggers: &["bklit", "@bklit", "chart component", "recharts", "d3 chart", "candlestick", "choropleth", "sunburst", "live chart", "streaming chart"] },
    Skill { topic: "bklit/vocabulary", name: "Chart vocabulary (Bklit UI)", when: "a chart or chart part described without its name", triggers: &["what's it called", "what is it called", "the line that follows", "shaded range", "crosshair", "lollipop", "stacked bar", "range band"] },
    Skill { topic: "bklit/migrate", name: "Migrate charts to Bklit (Bklit UI)", when: "moving a repo's charts from Recharts, shadcn charts or TanStack Charts", triggers: &["migrate charts", "recharts", "tanstack charts", "replace recharts", "chartcontainer"] },
    Skill { topic: "emil/emil-design-eng", name: "Design engineering (Emil Kowalski)", when: "the craft between design and code: interaction details, polish, feel", triggers: &["design engineering", "feel", "interaction", "micro-interaction", "details", "polish", "toast", "drawer", "sonner", "vaul"] },
    Skill { topic: "emil/animate", name: "Animate (Emil Kowalski)", when: "adding motion: easing, duration, springs, enter and exit", triggers: &["animate", "animation", "animations", "motion", "transition", "easing", "spring", "enter", "exit", "modal animation"] },
    Skill { topic: "emil/review-animations", name: "Review animations (Emil Kowalski)", when: "checking existing motion against a standard", triggers: &["review animation", "review the animation", "animation review", "motion review", "janky", "too slow", "feels off"] },
    Skill { topic: "emil/animation-performance", name: "Animation performance (Emil Kowalski)", when: "motion that stutters or costs too much", triggers: &["performance", "stutter", "jank", "60fps", "frame drop", "smooth"] },
    Skill { topic: "emil/break-ui", name: "Break the UI (Emil Kowalski)", when: "stress-testing a design with worst-case content", triggers: &["break", "edge case", "edge cases", "long text", "stress", "worst case", "overflow", "robust"] },
    Skill { topic: "emil/fix-layout-shift", name: "Fix layout shift (Emil Kowalski)", when: "content that jumps while loading or changing", triggers: &["layout shift", "cls", "jump", "jumps", "shift", "skeleton", "loading state"] },
    Skill { topic: "emil/mobile-native", name: "Mobile feel (Emil Kowalski)", when: "making a phone screen feel native", triggers: &["mobile", "phone", "touch", "native feel", "gesture", "swipe", "390"] },
    Skill { topic: "emil/pick-ui-library", name: "Pick a UI library (Emil Kowalski)", when: "choosing a component or primitive library", triggers: &["which library", "pick a library", "choose a library", "component library", "radix", "base ui", "react aria", "headless"] },
    Skill { topic: "feel-better", name: "Make interfaces feel better (Jakub Krehel)", when: "the small details: concentric radius, optical alignment, tabular numbers, hit areas", triggers: &["feel better", "feels better", "details", "polish", "radius", "alignment", "tabular", "hit area", "shadows", "refine", "crisp"] },
    Skill { topic: "ibelick/baseline-ui", name: "Baseline UI (ibelick)", when: "a quick clean-up of spacing, hierarchy and type", triggers: &["deslop", "clean up", "cleanup", "tidy", "spacing", "hierarchy", "quick pass", "baseline"] },
    Skill { topic: "ibelick/fixing-accessibility", name: "Fixing accessibility (ibelick)", when: "labels, keyboard, focus, contrast and form errors", triggers: &["accessibility", "a11y", "aria", "contrast", "keyboard", "screen reader", "wcag", "focus"] },
    Skill { topic: "ibelick/fixing-motion-performance", name: "Fixing motion performance (ibelick)", when: "animations that jank: compositor properties, blur, scroll-linked motion", triggers: &["motion performance", "jank", "stutter", "blur performance", "scroll animation", "will-change"] },
    Skill { topic: "ibelick/improve-ui", name: "Improve UI (ibelick)", when: "auditing a surface against its own design evidence and planning fixes", triggers: &["improve", "audit", "review the ui", "design drift", "inconsistent", "clean up the ui", "handoff"] },
    Skill { topic: "ibelick/create-design-md", name: "Create DESIGN.md (ibelick)", when: "documenting a product's design language", triggers: &["design.md", "design system doc", "document the design", "design language", "tokens doc", "style guide"] },
    Skill { topic: "ibelick/component-canvas", name: "Component canvas (ibelick)", when: "laying out a component's variants and states to explore them", triggers: &["variants", "component states", "explore components", "component canvas", "storybook"] },
    Skill { topic: "direction", name: "Direction", when: "anything new: decide the look before the first write", triggers: &["new", "from scratch", "create", "build", "start"] },
    Skill { topic: "polish", name: "Polish", when: "the pass before calling a design done, with the anti-slop list", triggers: &["polish", "finish", "final pass", "ship", "done", "slop", "generic"] },
    Skill { topic: "repo", name: "Linked repo", when: "designing against an app's code: its tokens, components, preview", triggers: &["repo", "codebase", "code", "component from", "push to code", "our app", "the app"] },
];

const LOGO_WORDS: &[&str] = &["logo", "wordmark", "monogram", "icon", "favicon", "lettermark", "emblem"];
const STYLE_PHRASES: &[&str] = &["in the style of", "style of", "inspired by", "extract", "study", "reference", "look like", "looks like"];

/// Words that say nothing about which skill applies ("and" once matched "Android and Material 3").
const STOP: &[&str] = &[
    "and", "the", "for", "with", "from", "into", "onto", "that", "this", "these", "those", "its", "our", "your", "their", "are", "was",
    "were", "has", "have", "had", "not", "but", "all", "any", "can", "will", "should", "would", "could", "make", "made", "makes", "get",
    "gets", "use", "using", "want", "need", "needs", "like", "more", "less", "very", "some", "one", "two", "new", "app", "about", "when",
    "what", "how", "why", "who", "out", "off", "over", "under", "then", "than", "also", "just", "only", "each", "every", "such",
];

fn words(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_alphanumeric() && c != '.' && c != '-' && c != '/')
        .map(|w| w.trim_matches(['.', '-', '/']).to_owned())
        .filter(|w| w.len() > 2 && !STOP.contains(&w.as_str()))
        .collect()
}

/// A task's meaningful words (no filler), for searching fonts, palettes and assets with it.
pub fn keywords(task: &str) -> String {
    words(&task.to_lowercase()).join(" ")
}

/// Whether `phrase` appears in `task` on word boundaries (so "ios" does not match "audios").
fn has_phrase(task: &str, phrase: &str) -> bool {
    let mut from = 0;
    while let Some(i) = task[from..].find(phrase) {
        let at = from + i;
        let end = at + phrase.len();
        let before = task[..at].chars().next_back().is_none_or(|c| !c.is_alphanumeric());
        let after = task[end..].chars().next().is_none_or(|c| !c.is_alphanumeric());
        if before && after {
            return true;
        }
        from = at + phrase.len().max(1);
    }
    false
}

fn by_topic(topic: &str) -> &'static Skill {
    SKILLS.iter().find(|s| s.topic == topic).expect("a skill the picker forces exists")
}

/// The skills a task calls for, best first, each with the reason it was picked. Deterministic:
/// a trigger phrase in the task scores 3, a task word in the skill's name 2, in its `when` 1.
/// Logo tasks always get `logo` first and "in the style of" tasks `extract-taste` first; any
/// other design task with fewer than two picks also gets `impeccable`.
pub fn pick(task: &str, limit: usize) -> Vec<(&'static Skill, String)> {
    let limit = limit.clamp(1, 4);
    let t = task.to_lowercase();
    let tw = words(&t);
    let mut scored: Vec<(i32, usize, &'static Skill, Vec<String>)> = SKILLS
        .iter()
        .enumerate()
        .filter_map(|(i, s)| {
            let mut score = 0;
            let mut hits: Vec<String> = Vec::new();
            for trig in s.triggers {
                if has_phrase(&t, trig) {
                    score += 3;
                    hits.push(format!("\"{trig}\""));
                }
            }
            let name = s.name.to_lowercase();
            let when = s.when.to_lowercase();
            for w in &tw {
                if hits.iter().any(|h| h.contains(w.as_str())) {
                    continue;
                }
                if has_phrase(&name, w) {
                    score += 2;
                    hits.push(w.clone());
                } else if has_phrase(&when, w) {
                    score += 1;
                    hits.push(w.clone());
                }
            }
            (score > 0).then_some((score, i, s, hits))
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut out: Vec<(&'static Skill, String)> = Vec::new();
    let push_front = |out: &mut Vec<(&'static Skill, String)>, topic: &str, why: String| {
        out.retain(|(s, _)| s.topic != topic);
        out.insert(0, (by_topic(topic), why));
    };
    for (_, _, s, hits) in &scored {
        out.push((s, format!("{} — matched {}", s.when, hits.join(", "))));
    }
    if let Some(p) = STYLE_PHRASES.iter().find(|p| has_phrase(&t, p)) {
        push_front(&mut out, "extract-taste", format!("building from a reference (\"{p}\"): measure its taste before the first write"));
    }
    if let Some(w) = LOGO_WORDS.iter().find(|w| has_phrase(&t, w)) {
        push_front(&mut out, "logo", format!("a {w}: the Logo skill comes first, every time"));
    }
    out.truncate(limit);
    if out.len() < 2 && !out.iter().any(|(s, _)| s.topic == "impeccable") {
        out.push((by_topic("impeccable"), "the default design skill: shape, refine and review any interface".into()));
    }
    out
}

/// The core skills a new Beryl starts with (D-213); the user changes them in Settings › Library
/// (D-214).
pub const DEFAULT_CORE: [&str; 3] = ["impeccable", "taste", "ui-ux-pro-max"];

/// A skill an agent can read: bundled, or installed in the library.
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
pub struct DesignSkill {
    pub topic: String,
    pub name: String,
    pub library: bool,
}

/// Every skill there is, bundled first, for choosing the core ones.
pub fn all_skills() -> Vec<DesignSkill> {
    SKILLS
        .iter()
        .filter(|s| !s.topic.starts_with("lib/"))
        .map(|s| DesignSkill { topic: s.topic.to_owned(), name: s.name.to_owned(), library: false })
        .chain(library_skills().into_iter().map(|s| DesignSkill { topic: s.topic, name: s.name, library: true }))
        .collect()
}

/// The core skills now: the user's list, kept to skills that exist (one uninstalled from the
/// library never blocks an agent).
pub fn core(app: &tauri::AppHandle) -> Vec<String> {
    use tauri::Manager;
    let list = app
        .try_state::<std::sync::Arc<crate::AppState>>()
        .map(|s| s.settings.lock().unwrap_or_else(|e| e.into_inner()).core_skills.clone())
        .unwrap_or_else(|| DEFAULT_CORE.iter().map(|s| (*s).to_owned()).collect());
    let lib: Vec<String> = library_skills().into_iter().map(|s| s.topic).collect();
    list.into_iter().filter(|t| crate::mcp::guide::has_topic(t) || lib.contains(t)).collect()
}

/// The skills a design task uses: the core ones, then the ones for its surface (a website, a web
/// app, a desktop app, a mobile app), as `(topic, why)`. The surface comes from the task's words;
/// with none named, the web set.
pub fn kit(task: &str, core: &[String]) -> Vec<(String, String)> {
    let t = task.to_lowercase();
    let any = |ws: &[&str]| ws.iter().any(|w| has_phrase(&t, w));
    let mut out: Vec<(String, String)> = core.iter().map(|c| (c.clone(), "core: every design".to_owned())).collect();
    let mut add = |topic: &str, why: &str| {
        if !out.iter().any(|(s, _)| s == topic) {
            out.push((topic.to_owned(), why.to_owned()));
        }
    };
    let mac = any(&["mac", "macos", "mac app"]);
    let win = any(&["windows", "win11", "windows app"]);
    let ios = any(&["ios", "iphone", "ipad"]);
    let android = any(&["android"]);
    let desktop = mac || win || any(&["desktop", "desktop app", "electron", "tauri"]);
    let mobile = ios || android || any(&["mobile", "phone", "mobile app", "app store"]);
    let dashboard = any(&["dashboard", "admin", "analytics", "console"]);
    if desktop {
        if mac || !win {
            add("macos", "desktop app");
        }
        if win || !mac {
            add("windows", "desktop app");
        }
    }
    if mobile {
        if ios || !android {
            add("ios", "mobile app");
        }
        if android || !ios {
            add("android", "mobile app");
        }
    }
    if dashboard {
        add("dashboards", "dashboard");
    }
    if !desktop && !mobile {
        let site = any(&["website", "site", "landing", "landing page", "homepage", "marketing", "portfolio", "pricing page"]);
        if site {
            add("website", "website");
            add("frontend-design", "website");
        }
        add("web-interface", "web");
        add("web", "web");
    }
    out
}

/// The "Skills" index the first `canvas_guide()` of a thread ends with: one line per skill.
pub fn index() -> String {
    let mut s = String::from(
        "\n\n# Skills\n\nBefore designing, call `pick_skills(\"<your task>\")` and read the topics it returns with `canvas_guide(topic)` before the first write. Every bundled skill:\n\n",
    );
    for k in SKILLS {
        s.push_str(&format!("- `{}`: {} — {}\n", k.topic, k.name, k.when));
    }
    s.push_str(&library_index(&library_skills()));
    let rest = library_others();
    if !rest.is_empty() {
        s.push_str(&format!("
Also in your library:

{rest}"));
    }
    s
}

/// Every item in the user's library, one line each with how to use it, for the instructions an
/// agent gets on connecting (D-202): nothing the user installed is hidden from a new session.
pub fn library_brief() -> String {
    let Some(lib) = crate::library::global() else { return String::new() };
    brief(&lib.items(), 24)
}

/// The library's fonts, icon sets, kits and styles (skills have their own index lines).
fn library_others() -> String {
    use crate::library::Kind;
    let Some(lib) = crate::library::global() else { return String::new() };
    let items: Vec<_> = lib.items().into_iter().filter(|i| !matches!(i.kind, Kind::Skill | Kind::Reference)).collect();
    brief(&items, 40)
}

fn brief(items: &[crate::library::Item], max: usize) -> String {
    let mut s = String::new();
    for i in items.iter().take(max) {
        s.push_str(&format!("- {} {}: {}
", i.kind.name(), i.name, i.usage()));
    }
    if items.len() > max {
        s.push_str(&format!("- and {} more: list_library
", items.len() - max));
    }
    s
}

/// A skill or reference the user installed in the library (D-200).
#[derive(Debug, Clone)]
pub struct LibSkill {
    pub topic: String,
    pub name: String,
    pub when: String,
    pub triggers: Vec<String>,
}

/// The library's skills and references, as the picker sees them.
pub fn library_skills() -> Vec<LibSkill> {
    use crate::library::Kind;
    let Some(lib) = crate::library::global() else { return Vec::new() };
    lib.items()
        .into_iter()
        .filter(|i| matches!(i.kind, Kind::Skill | Kind::Reference))
        .map(|i| LibSkill { topic: format!("lib/{}", i.slug), name: i.name, when: i.summary, triggers: i.triggers })
        .collect()
}

fn library_index(lib: &[LibSkill]) -> String {
    if lib.is_empty() {
        return String::new();
    }
    let mut s = String::from("\nYour library (installed by the user; `pick_skills` finds these too):\n\n");
    for k in lib {
        s.push_str(&format!("- `{}`: {} — {}\n", k.topic, k.name, k.when));
    }
    s
}

/// Library skills that fit a task, best first: a trigger phrase scores 3, a word of the name 2, a
/// word of the summary 1. Only clear matches (3 or more) are returned.
pub fn pick_library<'a>(task: &str, lib: &'a [LibSkill]) -> Vec<(i32, &'a LibSkill, String)> {
    let t = task.to_lowercase();
    let tw = words(&t);
    let mut out: Vec<(i32, &LibSkill, String)> = lib
        .iter()
        .filter_map(|k| {
            let mut score = 0;
            let mut hits: Vec<String> = Vec::new();
            for trig in &k.triggers {
                if trig.len() >= 3 && has_phrase(&t, trig) {
                    score += 3;
                    hits.push(format!("\"{trig}\""));
                }
            }
            let (name, when) = (k.name.to_lowercase().replace(['-', '_'], " "), k.when.to_lowercase());
            for w in &tw {
                if hits.iter().any(|h| h.contains(w.as_str())) {
                    continue;
                }
                if has_phrase(&name, w) {
                    score += 2;
                    hits.push(w.clone());
                } else if has_phrase(&when, w) {
                    score += 1;
                    hits.push(w.clone());
                }
            }
            (score >= 3).then(|| (score, k, format!("from your library: {} — matched {}", k.when, hits.join(", "))))
        })
        .collect();
    out.sort_by_key(|x| std::cmp::Reverse(x.0));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logo_tasks_get_the_logo_skill_first() {
        assert_eq!(pick("design a logo for a coffee brand", 3)[0].0.topic, "logo");
    }

    #[test]
    fn style_tasks_get_extract_taste_first() {
        assert_eq!(pick("build a pricing page in the style of linear.app", 3)[0].0.topic, "extract-taste");
    }

    #[test]
    fn motion_tasks_get_animation_skills() {
        assert!(pick("make the modal animation feel better", 3).iter().any(|(s, _)| s.topic.starts_with("emil/")));
    }

    #[test]
    fn library_tasks_get_the_library_guide() {
        let picks = pick("add a magic ui border beam to the pricing card", 3);
        assert_eq!(picks[0].0.topic, "ui-libraries", "{:?}", picks.iter().map(|p| p.0.topic).collect::<Vec<_>>());
    }

    #[test]
    fn a_vague_task_still_gets_two_skills() {
        let picks = pick("make it nicer", 3);
        assert!(!picks.is_empty() && picks.iter().any(|(s, _)| s.topic == "impeccable"));
    }

    #[test]
    fn limits_hold_and_reasons_are_given() {
        let picks = pick("redesign the hero of a SaaS landing page with a logo and an animation", 9);
        assert!(picks.len() <= 4);
        assert_eq!(picks[0].0.topic, "logo");
        assert!(picks.iter().all(|(_, why)| !why.is_empty()));
    }

    #[test]
    fn words_match_on_boundaries() {
        assert!(!pick("tidy the audios list", 4).iter().any(|(s, _)| s.topic == "ios"));
        assert!(pick("an ios settings screen", 4).iter().any(|(s, _)| s.topic == "ios"));
    }

    #[test]
    fn library_skills_are_picked_and_indexed() {
        let lib = vec![
            LibSkill { topic: "lib/acme-motion".into(), name: "acme-motion".into(), when: "Spring tuning for sheets".into(), triggers: vec!["spring physics".into()] },
            LibSkill { topic: "lib/tidy".into(), name: "Tidy".into(), when: "An open design canvas".into(), triggers: vec!["tidy".into()] },
        ];
        let picks = pick_library("tune the spring physics of the sheet", &lib);
        assert_eq!(picks.first().map(|p| p.1.topic.as_str()), Some("lib/acme-motion"));
        assert!(pick_library("a pricing page", &lib).is_empty());
        let idx = library_index(&lib);
        assert!(idx.contains("Your library") && idx.contains("`lib/tidy`"));
        assert!(library_index(&[]).is_empty());
    }

    #[test]
    fn chart_tasks_get_bklit() {
        let picks = pick("a revenue dashboard with an area chart and sparkline KPI cards", 3);
        assert!(picks.iter().any(|(s, _)| s.topic == "bklit/design"), "{:?}", picks.iter().map(|p| p.0.topic).collect::<Vec<_>>());
    }

    #[test]
    fn filler_words_never_pick_a_skill() {
        let picks = pick("a revenue dashboard with an area chart and sparkline KPI cards", 4);
        assert!(picks.iter().all(|(s, _)| s.topic != "android"), "{:?}", picks.iter().map(|p| p.0.topic).collect::<Vec<_>>());
        for (_, why) in pick("make the modal animation feel better", 3) {
            assert!(!why.contains(", make") && !why.contains(", the"), "{why}");
        }
    }

    #[test]
    fn every_kit_starts_with_the_core_and_adds_its_surface() {
        let core: Vec<String> = DEFAULT_CORE.iter().map(|s| (*s).to_owned()).collect();
        let topics = |t: &str| kit(t, &core).into_iter().map(|(s, _)| s).collect::<Vec<String>>();
        let has = |v: &[String], t: &str| v.iter().any(|x| x == t);
        for t in ["a landing page for a coffee brand", "a windows desktop app settings screen", "an iphone onboarding flow", "make it nicer"] {
            assert_eq!(topics(t)[..3], DEFAULT_CORE, "{t}");
        }
        // A user's own core list leads instead, library skills included.
        let mine = vec!["lib/house-style".to_owned(), "impeccable".to_owned()];
        assert_eq!(kit("a landing page", &mine)[..2].iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>(), ["lib/house-style", "impeccable"]);
        assert!(has(&topics("a landing page for a coffee brand"), "website"));
        assert_eq!(topics("a windows desktop app settings screen")[3..], ["windows"]);
        let desktop = topics("a desktop app for notes");
        assert!(has(&desktop, "windows") && has(&desktop, "macos"));
        assert_eq!(topics("an iphone onboarding flow")[3..], ["ios"]);
        let mobile = topics("a mobile banking app");
        assert!(has(&mobile, "ios") && has(&mobile, "android"));
        assert!(has(&topics("an analytics dashboard"), "dashboards"));
    }

    #[test]
    fn every_skill_topic_exists() {
        for s in SKILLS {
            assert!(crate::mcp::guide::has_topic(s.topic), "{}", s.topic);
        }
    }
}
