// SPDX-License-Identifier: AGPL-3.0-only
//! Finding visual references (D-248): ibelick's find-references skill, with Beryl's canvas as the
//! board. `search` reads open collections that need no key (The Met, Cleveland, V&A, NASA,
//! Wikimedia Commons, the App Store) and the images of a page the agent names, and returns them as
//! one labelled picture to choose from by eye; `board` checks the choice against the skill's rules
//! and lays it out as a frame whose pictures each link to their source.

use super::assets;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

pub const SOURCES: &[&str] = &["museum", "vam", "nasa", "commons", "appstore", "gallery"];
/// The skill's fields: an item's is one of these, so two leaps in one field show.
pub const FIELDS: &[&str] = &[
    "Photography", "Painting", "Drawing", "Print", "Sculpture", "Architecture", "Interior", "Product design", "Furniture", "Fashion", "Textile", "Craft", "Packaging", "Poster", "Book & editorial", "Type", "Logo",
    "Signs & flags", "Interface", "Website", "Game", "Film", "Science", "Engineering", "Nature", "Ritual", "Illustration", "Other",
];

#[derive(Debug, Clone, Default)]
pub struct Found {
    pub title: String,
    pub maker: String,
    pub date: String,
    /// Where it is and under what terms, as the board credits it.
    pub source: String,
    /// The page it links to.
    pub url: String,
    pub image: String,
    pub thumb: String,
}

/// What each session has been shown, by code (`A1`), so a board can name them.
type Shown = HashMap<String, (usize, HashMap<String, Found>)>;
static SHOWN: LazyLock<Mutex<Shown>> = LazyLock::new(Default::default);

fn text(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or_default().trim().to_owned()
}

fn clip(s: &str, n: usize) -> String {
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.chars().count() <= n { s } else { s.chars().take(n - 1).collect::<String>().trim_end().to_owned() + "…" }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Runs `f` over `items` on up to eight threads, keeping their order.
fn each<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let mut out = Vec::with_capacity(items.len());
    for part in items.chunks(8) {
        std::thread::scope(|s| {
            let hs: Vec<_> = part.iter().map(|i| s.spawn(|| f(i))).collect();
            out.extend(hs.into_iter().filter_map(|h| h.join().ok()));
        });
    }
    out
}

fn museum(q: &str, max: usize) -> Result<Vec<Found>, String> {
    let q = assets::url_encode(q);
    let (met, cma) = std::thread::scope(|s| {
        let met = s.spawn(|| -> Result<Vec<Found>, String> {
            let d = assets::fetch_json(&format!("https://collectionapi.metmuseum.org/public/collection/v1.1/search?hasImages=true&q={q}"))?;
            let ids: Vec<u64> = d["objectIDs"].as_array().into_iter().flatten().filter_map(Value::as_u64).take(max * 2).collect();
            let all = each(&ids, |id| assets::fetch_json(&format!("https://collectionapi.metmuseum.org/public/collection/v1/objects/{id}")).ok());
            Ok(all
                .into_iter()
                .flatten()
                .filter(|a| a["isPublicDomain"].as_bool() == Some(true) && !text(a, "primaryImageSmall").is_empty())
                .map(|a| {
                    let small = text(&a, "primaryImageSmall");
                    Found { title: text(&a, "title"), maker: text(&a, "artistDisplayName"), date: text(&a, "objectDate"), source: "The Met, public domain".into(), url: text(&a, "objectURL"), image: small.clone(), thumb: small }
                })
                .collect())
        });
        let cma = s.spawn(|| -> Result<Vec<Found>, String> {
            let d = assets::fetch_json(&format!("https://openaccess-api.clevelandart.org/api/artworks/?q={q}&cc0=1&has_image=1&limit={max}"))?;
            Ok(d["data"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|a| {
                    let web = a["images"]["web"]["url"].as_str()?.to_owned();
                    let maker = a["creators"][0]["description"].as_str().unwrap_or_default().to_owned();
                    Some(Found { title: text(a, "title"), maker, date: text(a, "creation_date"), source: "Cleveland Museum of Art, CC0".into(), url: text(a, "url"), image: web.clone(), thumb: web })
                })
                .collect())
        });
        (met.join().unwrap_or_else(|_| Err("failed".into())), cma.join().unwrap_or_else(|_| Err("failed".into())))
    });
    match (met, cma) {
        (Err(a), Err(b)) => Err(format!("The Met: {a}; Cleveland: {b}")),
        (a, b) => {
            // One from each in turn, so neither collection fills the sheet.
            let (mut a, mut b) = (a.unwrap_or_default().into_iter(), b.unwrap_or_default().into_iter());
            let mut out = Vec::new();
            loop {
                let (x, y) = (a.next(), b.next());
                if x.is_none() && y.is_none() {
                    break;
                }
                out.extend(x);
                out.extend(y);
            }
            Ok(out)
        }
    }
}

fn vam(q: &str, max: usize) -> Result<Vec<Found>, String> {
    let d = assets::fetch_json(&format!("https://api.vam.ac.uk/v2/objects/search?q={}&images_exist=1&page_size={}", assets::url_encode(q), max * 2))?;
    Ok(d["records"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| {
            let base = a["_images"]["_iiif_image_base_url"].as_str()?;
            let maker = a["_primaryMaker"]["name"].as_str().filter(|m| !m.to_lowercase().starts_with("unknown")).unwrap_or_default().to_owned();
            let title = Some(text(a, "_primaryTitle")).filter(|t| !t.is_empty()).unwrap_or_else(|| text(a, "objectType"));
            Some(Found {
                title,
                maker,
                date: text(a, "_primaryDate"),
                source: "V&A, non-commercial use".into(),
                url: format!("https://collections.vam.ac.uk/item/{}/", text(a, "systemNumber")),
                image: format!("{base}full/!900,900/0/default.jpg"),
                thumb: format!("{base}full/!330,330/0/default.jpg"),
            })
        })
        .collect())
}

fn nasa(q: &str, _max: usize) -> Result<Vec<Found>, String> {
    let d = assets::fetch_json(&format!("https://images-api.nasa.gov/search?q={}&media_type=image&page_size=40", assets::url_encode(q)))?;
    Ok(d["collection"]["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|i| {
            let thumb = i["links"][0]["href"].as_str()?.replace("http://", "https://");
            let a = &i["data"][0];
            let center = text(a, "center");
            Some(Found {
                title: text(a, "title"),
                maker: String::new(),
                date: text(a, "date_created").chars().take(4).collect(),
                source: format!("NASA{}{center}, public domain", if center.is_empty() { "" } else { " " }),
                url: format!("https://images.nasa.gov/details/{}", assets::url_encode(&text(a, "nasa_id"))),
                image: if thumb.ends_with("~thumb.jpg") { thumb.replace("~thumb.jpg", "~medium.jpg") } else { thumb.clone() },
                thumb,
            })
        })
        .collect())
}

fn commons(q: &str, max: usize) -> Result<Vec<Found>, String> {
    let url = format!(
        "https://commons.wikimedia.org/w/api.php?action=query&format=json&generator=search&gsrnamespace=6&gsrlimit={}&gsrsearch={}&prop=imageinfo&iiprop=url|size|mime|extmetadata&iiurlwidth=960",
        max * 2,
        assets::url_encode(q)
    );
    let mut d = assets::fetch_json(&url)?;
    // "Too busy" passes within seconds.
    for wait in [2, 4] {
        if d["error"].is_null() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_secs(wait));
        d = assets::fetch_json(&url)?;
    }
    if let Some(e) = d["error"]["info"].as_str() {
        return Err(e.to_owned());
    }
    let mut pages: Vec<&Value> = d["query"]["pages"].as_object().into_iter().flat_map(|o| o.values()).collect();
    pages.sort_by_key(|p| p["index"].as_i64().unwrap_or(0));
    Ok(pages
        .into_iter()
        .filter_map(|p| {
            let i = &p["imageinfo"][0];
            if !matches!(i["mime"].as_str()?, "image/jpeg" | "image/png" | "image/webp" | "image/tiff" | "image/svg+xml") {
                return None;
            }
            let image = i["thumburl"].as_str().or(i["url"].as_str())?.to_owned();
            let m = |k: &str| assets::strip_tags(i["extmetadata"][k]["value"].as_str().unwrap_or_default());
            let title = p["title"].as_str()?.trim_start_matches("File:");
            let lic = m("LicenseShortName");
            Some(Found {
                title: title.rsplit_once('.').map_or(title, |(t, _)| t).to_owned(),
                maker: m("Artist"),
                date: clip(&m("DateTimeOriginal"), 24),
                source: format!("Wikimedia Commons, {}", if lic.is_empty() { "see licence" } else { &lic }),
                url: text(i, "descriptionurl"),
                thumb: image.clone(),
                image,
            })
        })
        .collect())
}

fn appstore(q: &str, max: usize) -> Result<Vec<Found>, String> {
    let d = assets::fetch_json(&format!("https://itunes.apple.com/search?term={}&entity=software&country=us&limit={}", assets::url_encode(q), max.div_ceil(2)))?;
    let sized = |s: &str, to: &str| match s.rsplit_once('/') {
        Some((dir, file)) if file.contains('x') => format!("{dir}/{to}.jpg"),
        _ => s.to_owned(),
    };
    Ok(d["results"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|a| {
            let (name, by) = (text(a, "trackName"), text(a, "artistName"));
            let url = text(a, "trackViewUrl").split('?').next().unwrap_or_default().to_owned();
            a["screenshotUrls"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .take(2)
                .enumerate()
                .map(|(i, s)| Found { title: format!("{name}, screen {}", i + 1), maker: by.clone(), date: String::new(), source: "App Store".into(), url: url.clone(), image: sized(s, "600x0w"), thumb: sized(s, "300x0w") })
                .collect::<Vec<_>>()
        })
        .collect())
}

/// The entities page titles and attributes carry.
fn decode(s: &str) -> String {
    [("&quot;", "\""), ("&#39;", "'"), ("&#x27;", "'"), ("&rsquo;", "\u{2019}"), ("&ndash;", "\u{2013}"), ("&mdash;", "\u{2014}"), ("&nbsp;", " "), ("&lt;", "<"), ("&gt;", ">"), ("&amp;", "&")]
        .iter()
        .fold(s.to_owned(), |s, (e, c)| s.replace(e, c))
}

/// An attribute's value from a tag's text.
fn attr(tag: &str, name: &str) -> Option<String> {
    let low = tag.to_ascii_lowercase();
    let mut from = 0;
    while let Some(i) = low[from..].find(name) {
        let at = from + i;
        from = at + name.len();
        let before = low[..at].chars().next_back();
        let rest = tag[from..].trim_start();
        if !before.is_some_and(char::is_whitespace) || !rest.starts_with('=') {
            continue;
        }
        let v = rest[1..].trim_start();
        let v = match v.chars().next()? {
            q @ ('"' | '\'') => v[1..].split(q).next()?,
            _ => v.split(|c: char| c.is_whitespace() || c == '>').next()?,
        };
        return Some(decode(v).trim().to_owned()).filter(|v| !v.is_empty());
    }
    None
}

/// The pictures on a page, each with the link around it. Icons, logos and data URLs are left out.
fn images_in(html: &str, page: &str, main_only: bool) -> Vec<Found> {
    let Ok(base) = tauri::Url::parse(page) else { return Vec::new() };
    let host = base.host_str().unwrap_or_default().trim_start_matches("www.").to_owned();
    let abs = |u: &str| base.join(u).ok().filter(|u| matches!(u.scheme(), "http" | "https")).map(|u| u.to_string());
    let mut page_title = String::new();
    let mut main = None;
    let mut out: Vec<Found> = Vec::new();
    let mut link: Option<String> = None;
    let mut rest = html;
    while let Some(i) = rest.find('<') {
        rest = &rest[i + 1..];
        let end = rest.find('>').unwrap_or(rest.len());
        let tag = &rest[..end];
        let name: String = tag.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '/').collect::<String>().to_ascii_lowercase();
        match name.as_str() {
            "title" if page_title.is_empty() => page_title = clip(&decode(rest[end..].trim_start_matches('>').split('<').next().unwrap_or_default()), 90),
            "meta" if main.is_none() && attr(tag, "property").as_deref() == Some("og:image") => main = attr(tag, "content").and_then(|u| abs(&u)),
            "a" => link = attr(tag, "href").and_then(|u| abs(&u)),
            "/a" => link = None,
            "img" | "source" => {
                // The largest of a srcset, else the lazy source, else src.
                let largest = attr(tag, "srcset").or_else(|| attr(tag, "data-srcset")).and_then(|s| {
                    s.split(", ")
                        .filter_map(|c| {
                            let mut p = c.split_whitespace();
                            let u = p.next()?.to_owned();
                            let w = p.next().and_then(|w| w.trim_end_matches(['w', 'x']).parse::<f64>().ok()).unwrap_or(1.0);
                            (w <= 2000.0).then_some((w, u))
                        })
                        .max_by(|a, b| a.0.total_cmp(&b.0))
                        .map(|(_, u)| u)
                });
                let Some(src) = largest.or_else(|| attr(tag, "data-src")).or_else(|| attr(tag, "src")).filter(|s| !s.starts_with("data:")).and_then(|u| abs(&u)) else { continue };
                let low = src.to_ascii_lowercase();
                let small = attr(tag, "width").and_then(|w| w.parse::<f64>().ok()).is_some_and(|w| w < 120.0);
                if small || low.contains(".svg") || ["logo", "icon", "avatar", "sprite", "pixel", "badge"].iter().any(|w| low.contains(w)) || out.iter().any(|f| f.image == src) {
                    continue;
                }
                out.push(Found { title: clip(&attr(tag, "alt").unwrap_or_default(), 90), source: host.clone(), url: link.clone().unwrap_or_else(|| page.to_owned()), thumb: src.clone(), image: src, ..Found::default() });
            }
            _ => {}
        }
        rest = &rest[end..];
    }
    for f in &mut out {
        if f.title.is_empty() {
            f.title = page_title.clone();
        }
    }
    if main_only {
        let one = main.or_else(|| out.first().map(|f| f.image.clone()));
        return one.map(|m| Found { title: page_title, source: host, url: page.to_owned(), thumb: m.clone(), image: m, ..Found::default() }).into_iter().collect();
    }
    out
}

fn gallery(url: &str, main_only: bool) -> Result<Vec<Found>, String> {
    let url = if assets::is_http_url(url) { url.to_owned() } else { format!("https://{url}") };
    let (bytes, _) = assets::fetch_bytes(&url, 4 * 1024 * 1024)?;
    Ok(images_in(&String::from_utf8_lossy(&bytes), &url, main_only))
}

/// One search as the agent asked for it.
#[derive(Debug, Clone)]
pub struct Search {
    pub source: String,
    pub query: String,
    pub trait_: String,
    pub main: bool,
}

pub fn parse(a: &Value) -> Result<Vec<Search>, String> {
    let list = a.get("searches").and_then(Value::as_array).ok_or("searches: [{source, query, trait}]")?;
    if list.is_empty() || list.len() > 4 {
        return Err("1 to 4 searches a call; send several calls for a longer plan".into());
    }
    list.iter()
        .map(|s| {
            let (source, query) = (text(s, "source").to_lowercase(), text(s, "query"));
            if !SOURCES.contains(&source.as_str()) {
                return Err(format!("source is one of {}", SOURCES.join(", ")));
            }
            if query.is_empty() {
                return Err(format!("{source}: missing query{}", if source == "gallery" { " (the page's URL)" } else { "" }));
            }
            Ok(Search { source, query, trait_: text(s, "trait"), main: s.get("main").and_then(Value::as_bool).unwrap_or(false) })
        })
        .collect()
}

/// A search's results with their thumbnails as data URLs, ready to draw.
pub struct Row {
    pub search: Search,
    pub found: Vec<(Found, String)>,
    pub error: Option<String>,
}

/// A picture as a small JPEG data URL, or nothing when it is no picture or a tiny one.
fn small(url: &str, max: u32) -> Option<String> {
    let (bytes, _) = assets::fetch_bytes(url, 8 * 1024 * 1024).ok()?;
    let img = image::load_from_memory(&bytes).ok()?;
    if img.width().min(img.height()) < 100 {
        return None;
    }
    jpeg(&img.thumbnail(max, max))
}

fn jpeg(img: &image::DynamicImage) -> Option<String> {
    use base64::Engine;
    let mut out = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(img.to_rgb8()).write_to(&mut out, image::ImageFormat::Jpeg).ok()?;
    Some(format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(out.into_inner())))
}

/// Runs the searches together (blocking).
pub fn run(searches: Vec<Search>, max: usize) -> Vec<Row> {
    std::thread::scope(|s| {
        let hs: Vec<_> = searches
            .into_iter()
            .map(|q| {
                s.spawn(move || {
                    let r = match q.source.as_str() {
                        "museum" => museum(&q.query, max),
                        "vam" => vam(&q.query, max),
                        "nasa" => nasa(&q.query, max),
                        "commons" => commons(&q.query, max),
                        "appstore" => appstore(&q.query, max),
                        _ => gallery(&q.query, q.main),
                    };
                    match r {
                        Ok(list) => {
                            // A few spare, for the ones whose picture does not load.
                            let list: Vec<Found> = list.into_iter().filter(|f| assets::is_http_url(&f.image) && assets::is_http_url(&f.url)).take(max + max / 2).collect();
                            let pics = each(&list, |f| small(&f.thumb, 320));
                            let found = list.into_iter().zip(pics).filter_map(|(f, p)| Some((f, p?))).take(max).collect();
                            Row { search: q, found, error: None }
                        }
                        Err(e) => Row { search: q, found: Vec::new(), error: Some(e) },
                    }
                })
            })
            .collect();
        hs.into_iter().filter_map(|h| h.join().ok()).collect()
    })
}

/// `0` is A, `25` is Z, `26` is AA.
fn letters(mut n: usize) -> String {
    let mut s = String::new();
    loop {
        s.insert(0, (b'A' + (n % 26) as u8) as char);
        if n < 26 {
            return s;
        }
        n = n / 26 - 1;
    }
}

const COLS: usize = 6;
const TILE: (usize, usize) = (220, 190);

/// The labelled sheet (its HTML and height) and what each code is; the codes stay valid for `session`.
pub fn sheet(session: &str, rows: Vec<Row>) -> (String, f64, Value) {
    let mut all = SHOWN.lock().unwrap_or_else(|e| e.into_inner());
    if all.len() > 64 {
        all.clear();
    }
    let (next, shown) = all.entry(session.to_owned()).or_default();
    let mut html = String::new();
    let mut h = 24;
    let mut out = Vec::new();
    for row in rows {
        let letter = letters(*next);
        *next += 1;
        let head = format!("{letter} · {} · {}{}", row.search.source, row.search.query, if row.search.trait_.is_empty() { String::new() } else { format!(" · {}", row.search.trait_) });
        html.push_str(&format!("<h2>{}</h2><div class=g>", esc(&clip(&head, 150))));
        let mut items = Vec::new();
        for (i, (f, pic)) in row.found.iter().enumerate() {
            let code = format!("{letter}{}", i + 1);
            html.push_str(&format!("<figure><img src=\"{pic}\"><b>{code}</b><p>{}</p></figure>", esc(&clip(&f.title, 34))));
            items.push(json!({"code": code, "title": clip(&f.title, 120), "maker": clip(&f.maker, 80), "date": f.date, "source": f.source, "url": f.url}));
            shown.insert(code, f.clone());
        }
        if items.is_empty() {
            html.push_str(if row.error.is_some() { "<p>This source did not answer; try again</p>" } else { "<p>Nothing found</p>" });
        }
        html.push_str("</div>");
        h += 40 + row.found.len().div_ceil(COLS).max(1) * (TILE.1 + 34);
        out.push(json!({"search": letter, "source": row.search.source, "query": row.search.query, "trait": row.search.trait_, "error": row.error, "items": items}));
    }
    let doc = format!(
        "<!doctype html><meta charset=utf-8><style>*{{margin:0;box-sizing:border-box}}body{{background:#fff;color:#111;font:12px/16px system-ui;padding:12px 16px}}h2{{font:600 14px/20px system-ui;margin:12px 0 8px;height:20px;overflow:hidden}}.g{{display:grid;grid-template-columns:repeat({COLS},{}px);gap:8px}}figure{{position:relative;height:{}px}}img{{width:100%;height:{}px;object-fit:contain;background:#f1f1f1}}b{{position:absolute;left:4px;top:4px;background:#111;color:#fff;padding:1px 6px;border-radius:4px;font-size:13px}}p{{height:16px;overflow:hidden;white-space:nowrap}}</style>{html}",
        TILE.0,
        TILE.1 + 26,
        TILE.1
    );
    (doc, h as f64, json!(out))
}

pub const SHEET_WIDTH: f64 = 1400.0;

pub struct Item {
    pub found: Found,
    pub thread: String,
    pub field: String,
    pub leap: bool,
    pub why: String,
}

pub struct Thread {
    pub id: String,
    pub label: String,
    pub note: String,
}

pub struct Board {
    pub title: String,
    pub note: String,
    pub threads: Vec<Thread>,
    pub items: Vec<Item>,
    pub reference: Option<String>,
    /// What would make it better; it is made anyway.
    pub advice: Vec<String>,
}

/// Reads a board and checks it as the skill does: what breaks it is an error, the rest is advice.
pub fn check(session: &str, a: &Value) -> Result<Board, String> {
    let shown = SHOWN.lock().unwrap_or_else(|e| e.into_inner()).get(session).map(|(_, m)| m.clone()).unwrap_or_default();
    let mut bad = Vec::new();
    let threads: Vec<Thread> = a
        .get("threads")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|t| Thread { id: text(t, "id"), label: text(t, "label"), note: text(t, "note") })
        .filter(|t| !t.id.is_empty())
        .collect();
    if threads.len() < 3 {
        bad.push(format!("{} threads: a board needs 3 or more traits", threads.len()));
    }
    for t in threads.iter().filter(|t| t.label.is_empty()) {
        bad.push(format!("thread {} has no label", t.id));
    }
    let mut items = Vec::new();
    for i in a.get("items").and_then(Value::as_array).into_iter().flatten() {
        let code = text(i, "code").to_uppercase();
        let Some(mut found) = shown.get(&code).cloned() else {
            bad.push(format!("{code:?} is not a code from search_references in this session"));
            continue;
        };
        for (k, to) in [("title", &mut found.title), ("maker", &mut found.maker)] {
            if let Some(v) = i.get(k).and_then(Value::as_str).map(str::trim).filter(|v| !v.is_empty()) {
                *to = v.to_owned();
            }
        }
        let (thread, field, why) = (text(i, "thread"), text(i, "field"), text(i, "why"));
        if !threads.iter().any(|t| t.id == thread) {
            bad.push(format!("{code}: no thread {thread:?}"));
        }
        if !FIELDS.iter().any(|f| f.eq_ignore_ascii_case(&field)) {
            bad.push(format!("{code}: field is one of {}", FIELDS.join(", ")));
        }
        if why.is_empty() {
            bad.push(format!("{code}: say why it is here (what it shares)"));
        }
        items.push(Item { found, thread, field, leap: i.get("leap").and_then(Value::as_bool).unwrap_or(false), why });
    }
    if items.len() < 9 {
        bad.push(format!("{} items: a board needs 9 or more", items.len()));
    }
    if items.len() > 36 {
        bad.push(format!("{} items: 36 at most", items.len()));
    }
    let field = text(a, "field");
    if !FIELDS.iter().any(|f| f.eq_ignore_ascii_case(&field)) {
        bad.push(format!("field (the reference's own) is one of {}", FIELDS.join(", ")));
    } else if !items.iter().any(|i| i.field.eq_ignore_ascii_case(&field)) {
        bad.push(format!("no item of the reference's own kind ({field}) with another subject"));
    }
    let title = text(a, "title");
    if title.is_empty() {
        bad.push("missing title".into());
    }
    if !bad.is_empty() {
        bad.dedup();
        return Err(format!("The board is a draft; nothing was made.\n- {}", bad.join("\n- ")));
    }
    let mut advice = Vec::new();
    for t in &threads {
        let mine: Vec<&Item> = items.iter().filter(|i| i.thread == t.id).collect();
        if !mine.iter().any(|i| i.leap) {
            advice.push(format!("\"{}\" has no leap into another field", t.label));
        }
        if mine.len() < 3 {
            advice.push(format!("\"{}\" has {} items; 3 to 6 read as a thread", t.label, mine.len()));
        }
    }
    let mut leaps: Vec<String> = items.iter().filter(|i| i.leap).map(|i| i.field.to_lowercase()).collect();
    leaps.sort();
    for w in leaps.windows(2).filter(|w| w[0] == w[1]) {
        advice.push(format!("two leaps in {}", w[0]));
    }
    let mut makers: Vec<String> = items.iter().map(|i| i.found.maker.to_lowercase()).filter(|m| !m.is_empty()).collect();
    makers.sort();
    for w in makers.windows(2).filter(|w| w[0] == w[1]) {
        advice.push(format!("{} appears more than once", w[0]));
    }
    if items.iter().filter(|i| i.field.eq_ignore_ascii_case(&field)).count() * 2 > items.len() {
        advice.push(format!("more than half the board is {field}; at least half should come from other fields"));
    }
    advice.dedup();
    Ok(Board { title, note: text(a, "note"), threads, items, reference: a.get("reference").and_then(Value::as_str).map(str::to_owned), advice })
}

/// A picture on the board: its `beryl-asset:` address and size.
#[derive(Clone)]
pub struct Pic {
    pub src: String,
    pub w: f64,
    pub h: f64,
}

pub const BOARD_WIDTH: f64 = 1600.0;
const PAD: f64 = 64.0;
const GAP: f64 = 20.0;
const ROW_H: f64 = 260.0;

/// The board as HTML, and its height: the reference beside the title, then a row of pictures for
/// each thread, each with its title, maker and what it shares.
pub fn board_html(b: &Board, pics: &[Pic], reference: Option<&Pic>) -> (String, f64) {
    let wide = BOARD_WIDTH - PAD * 2.0;
    let mut y = PAD;
    let mut s = String::from("<div data-b-name=\"Board\" style=\"position:relative;box-sizing:border-box;width:1600px;padding:64px;background:#ffffff;color:#141414;font-family:Geist,Inter,system-ui,sans-serif;display:flex;flex-direction:column;gap:56px\">");
    let head_h = match reference {
        Some(r) => {
            let k = (420.0 / r.w).min(320.0 / r.h);
            let (w, h) = ((r.w * k).round(), (r.h * k).round());
            s.push_str(&format!("<header data-b-name=\"Reference\" style=\"display:flex;gap:40px;align-items:flex-end\"><img src=\"{}\" alt=\"The reference\" style=\"width:{w}px;height:{h}px;object-fit:cover;display:block\">", esc(&r.src)));
            h.max(130.0)
        }
        None => {
            s.push_str("<header data-b-name=\"Reference\" style=\"display:flex;gap:40px;align-items:flex-end\">");
            130.0
        }
    };
    s.push_str(&format!("<div style=\"display:flex;flex-direction:column;gap:12px;max-width:760px\"><h1 style=\"margin:0;font-size:44px;line-height:48px;font-weight:600;letter-spacing:-0.025em\">{}</h1><p style=\"margin:0;font-size:16px;line-height:24px;color:#5c5c5c\">{}</p></div></header>", esc(&b.title), esc(&b.note)));
    y += head_h + 56.0;
    for t in &b.threads {
        let mine: Vec<(&Item, &Pic)> = b.items.iter().zip(pics).filter(|(i, _)| i.thread == t.id).collect();
        if mine.is_empty() {
            continue;
        }
        s.push_str(&format!("<section data-b-name=\"{0}\" style=\"display:flex;flex-direction:column;gap:18px\"><div style=\"display:flex;gap:16px;align-items:baseline\"><h2 style=\"margin:0;font-size:20px;line-height:28px;font-weight:600;letter-spacing:-0.01em;white-space:nowrap\">{0}</h2><p style=\"margin:0;font-size:14px;line-height:20px;color:#6b6b6b\">{1}</p></div><div style=\"display:flex;flex-wrap:wrap;gap:28px 20px;align-items:flex-start\">", esc(&t.label), esc(&t.note)));
        let mut x = 0.0;
        let mut rows = 1.0;
        for (i, p) in &mine {
            let w = (ROW_H * p.w / p.h).clamp(170.0, 520.0).round();
            if x > 0.0 && x + w > wide {
                rows += 1.0;
                x = 0.0;
            }
            x += w + GAP;
            let by = [i.found.maker.as_str(), i.found.source.as_str()].into_iter().filter(|v| !v.is_empty()).map(|v| clip(v, 48)).collect::<Vec<_>>().join(" · ");
            s.push_str(&format!(
                "<figure data-b-name=\"{name}\" style=\"margin:0;width:{w}px;display:flex;flex-direction:column;gap:8px\"><a href=\"{url}\" style=\"display:block\"><img src=\"{src}\" alt=\"{name}\" style=\"display:block;width:{w}px;height:{ROW_H}px;object-fit:cover;background:#f2f2f2\"></a><figcaption style=\"display:flex;flex-direction:column;gap:2px;height:92px;overflow:hidden\"><a href=\"{url}\" style=\"font-size:13px;line-height:18px;font-weight:500;color:#141414;text-decoration:none;white-space:nowrap;overflow:hidden;text-overflow:ellipsis\">{name}</a><span style=\"font-size:12px;line-height:16px;color:#6b6b6b;white-space:nowrap;overflow:hidden;text-overflow:ellipsis\">{by}</span><span style=\"font-size:12px;line-height:17px;color:#3d3d3d\">{why}</span></figcaption></figure>",
                name = esc(&clip(&i.found.title, 70)),
                url = esc(&i.found.url),
                src = esc(&p.src),
                by = esc(&by),
                why = esc(&clip(&i.why, 110)),
            ));
        }
        s.push_str("</div></section>");
        y += 46.0 + rows * (ROW_H + 100.0) + (rows - 1.0) * 28.0 + 56.0;
    }
    s.push_str("</div>");
    (s, y - 56.0 + PAD)
}

/// Copies the board's pictures into the project (blocking). A larger picture that will not load
/// falls back to its thumbnail.
pub fn import(dir: &std::path::Path, items: &[Item]) -> Result<Vec<Pic>, String> {
    let bytes = each(items, |i| {
        [&i.found.image, &i.found.thumb].into_iter().find_map(|u| {
            let (b, _) = assets::fetch_bytes(u, 12 * 1024 * 1024).ok()?;
            let img = image::load_from_memory(&b).ok()?;
            // Big enough for the board at 2×, no more.
            let img = if img.height() > 640 { img.resize(1400, 640, image::imageops::FilterType::Triangle) } else { img };
            let mut out = std::io::Cursor::new(Vec::new());
            image::DynamicImage::ImageRgb8(img.to_rgb8()).write_to(&mut out, image::ImageFormat::Jpeg).ok()?;
            Some((out.into_inner(), f64::from(img.width()), f64::from(img.height())))
        })
    });
    // The manifest is one file: written one at a time.
    items
        .iter()
        .zip(bytes)
        .map(|(i, b)| {
            let (b, w, h) = b.ok_or_else(|| format!("the picture of \"{}\" would not load; choose another", i.found.title))?;
            let credit = [i.found.maker.as_str(), i.found.url.as_str()].into_iter().filter(|v| !v.is_empty()).collect::<Vec<_>>().join(", ");
            let v = assets::import_asset_bytes(dir, b, Some("image/jpeg"), &i.found.image, Some(&format!("Reference only: {}", i.found.source)), Some(&credit), Some(&clip(&i.found.title, 40)))?;
            Ok(Pic { src: v["url"].as_str().unwrap_or_default().to_owned(), w, h })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_gives_its_pictures_with_their_links() {
        let html = r#"<title>Work &amp; more</title><meta property="og:image" content="/og.jpg"><img src="/logo.png">
            <a href="/one"><img alt="A chair" src="tiny.jpg" srcset="a.jpg 400w, b.jpg 1200w, c.jpg 4000w"></a><img data-src="//cdn.x.com/two.webp" src="data:image/gif;base64,AA">
            <img src="x.jpg" width="40"><a href="javascript:alert(1)"><img src="three.png"></a>"#;
        let f = images_in(html, "https://www.maker.com/work/", false);
        let got: Vec<(&str, &str, &str)> = f.iter().map(|f| (f.image.as_str(), f.url.as_str(), f.title.as_str())).collect();
        assert_eq!(
            got,
            [
                ("https://www.maker.com/work/b.jpg", "https://www.maker.com/one", "A chair"),
                ("https://cdn.x.com/two.webp", "https://www.maker.com/work/", "Work & more"),
                ("https://www.maker.com/work/three.png", "https://www.maker.com/work/", "Work & more"),
            ]
        );
        assert_eq!(f[0].source, "maker.com");
        assert_eq!(images_in(html, "https://maker.com/", true)[0].image, "https://maker.com/og.jpg");
    }

    #[test]
    fn a_sheet_names_its_results_and_a_board_checks_them() {
        assert_eq!((letters(0), letters(25), letters(26)), ("A".into(), "Z".into(), "AA".into()));
        let row = |n: usize| Row {
            search: Search { source: "vam".into(), query: "chair".into(), trait_: "seam".into(), main: false },
            found: (0..n).map(|i| (Found { title: format!("T{i}"), maker: format!("M{i}"), url: "https://x.com/a".into(), image: "https://x.com/a.jpg".into(), source: "V&A".into(), ..Default::default() }, "data:,".into())).collect(),
            error: None,
        };
        let (_, _, out) = sheet("s1", vec![row(7), row(7)]);
        assert_eq!(out[1]["items"][6]["code"], "B7");
        let item = |c: &str, t: &str, f: &str| json!({"code": c, "thread": t, "field": f, "why": "One seam", "leap": f == "Craft"});
        let mut items: Vec<Value> = (1..=7).map(|i| item(&format!("A{i}"), ["a", "b", "c"][i % 3], if i == 1 { "Fashion" } else { "Print" })).collect();
        let threads = json!([{"id": "a", "label": "Seam"}, {"id": "b", "label": "Slit"}, {"id": "c", "label": "Fold"}]);
        let e = check("s1", &json!({"title": "Black seam", "field": "Fashion", "threads": threads, "items": items})).err().unwrap();
        assert!(e.contains("9 or more"), "{e}");
        items.push(item("b1", "a", "Craft"));
        items.push(item("B2", "b", "Craft"));
        let b = check("s1", &json!({"title": "Black <seam>", "field": "Fashion", "threads": threads, "items": items})).unwrap();
        assert!(b.advice.iter().any(|a| a.contains("two leaps in craft")), "{:?}", b.advice);
        let pics = vec![Pic { src: "beryl-asset:x.jpg".into(), w: 400.0, h: 300.0 }; b.items.len()];
        let (html, h) = board_html(&b, &pics, None);
        assert!(html.contains("Black &lt;seam&gt;") && html.matches("<figure").count() == 9 && h > 1000.0);
        assert!(check("other", &json!({"title": "x", "field": "Fashion", "threads": threads, "items": items})).err().unwrap().contains("not a code"), "codes belong to a session");
    }
}
