// SPDX-License-Identifier: AGPL-3.0-only
//! Where library items come from (D-200): links pulled out of whatever the user pasted, GitHub
//! repos fetched as a zip (no git needed), and plain https files. Everything is read into memory
//! as a [`Tree`]; nothing from a source is ever run.

use std::collections::{BTreeMap, HashMap};
use std::io::Read;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// At most this much is downloaded for one source.
pub const MAX_DOWNLOAD: usize = 50 * 1024 * 1024;
/// At most this many files are read from one repo.
pub const MAX_FILES: usize = 5000;
/// Files larger than this are left out of the tree (fonts are under it; videos and builds aren't).
pub const MAX_FILE: usize = 10 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Source {
    GitHub { owner: String, repo: String, reference: Option<String>, path: Option<String> },
    /// Any other https address: a docs or demo page, a raw file, a zip.
    Url(String),
}

impl Source {
    pub fn label(&self) -> String {
        match self {
            Source::GitHub { owner, repo, reference, path } => {
                let mut s = format!("https://github.com/{owner}/{repo}");
                if let Some(p) = path {
                    s.push_str(&format!("/tree/{}/{p}", reference.as_deref().unwrap_or("HEAD")));
                }
                s
            }
            Source::Url(u) => u.clone(),
        }
    }
}

/// Hosts whose first two path parts are never `owner/repo`.
const NOT_GITHUB_REPO: &[&str] = &["orgs", "topics", "features", "marketplace", "sponsors", "settings", "explore", "collections", "trending", "login"];

fn trim_url(s: &str) -> &str {
    s.trim().trim_end_matches(['.', ',', ';', ':', ')', ']', '>', '"', '\'', '!', '?'])
}

/// One source from a link, a github URL, `owner/repo`, or a bare domain (`bklit.com`).
/// `http://` is upgraded to `https://`; any other scheme is refused.
pub fn parse(raw: &str) -> Option<Source> {
    let s = trim_url(raw);
    if s.is_empty() {
        return None;
    }
    let lower = s.to_ascii_lowercase();
    let rest = if let Some(r) = lower.strip_prefix("https://") {
        r
    } else if let Some(r) = lower.strip_prefix("http://") {
        r
    } else if lower.contains("://") {
        return None;
    } else {
        lower.as_str()
    };
    // Keep the original case of paths: offset into `s` by the scheme's length.
    let rest_orig = &s[s.len() - rest.len()..];
    let rest_orig = rest_orig.strip_prefix("www.").unwrap_or(rest_orig);
    if let Some(gh) = rest_orig.strip_prefix("github.com/").or_else(|| rest_orig.strip_prefix("GitHub.com/")) {
        return github(gh);
    }
    if let Some(raw) = rest_orig.strip_prefix("raw.githubusercontent.com/") {
        // owner/repo/ref/path
        let parts: Vec<&str> = raw.splitn(4, '/').collect();
        if parts.len() == 4 {
            return Some(Source::GitHub { owner: parts[0].into(), repo: parts[1].into(), reference: Some(parts[2].into()), path: Some(parts[3].into()) });
        }
    }
    let host = rest_orig.split(['/', '?', '#']).next().unwrap_or("");
    let looks_like_host = host.contains('.') && host.split('.').all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'));
    if looks_like_host && host.rsplit('.').next().is_some_and(|tld| tld.len() >= 2 && tld.chars().all(|c| c.is_ascii_alphabetic())) {
        return Some(Source::Url(format!("https://{rest_orig}")));
    }
    None
}

fn github(path: &str) -> Option<Source> {
    let path = path.split(['?', '#']).next().unwrap_or("").trim_end_matches('/');
    let parts: Vec<&str> = path.split('/').collect();
    let (owner, repo) = (*parts.first()?, *parts.get(1)?);
    if owner.is_empty() || repo.is_empty() || NOT_GITHUB_REPO.contains(&owner) {
        return None;
    }
    let repo = repo.trim_end_matches(".git").to_owned();
    let (reference, sub) = match parts.get(2) {
        Some(&"tree") | Some(&"blob") => (parts.get(3).map(|r| (*r).to_owned()), (parts.len() > 4).then(|| parts[4..].join("/"))),
        _ => (None, None),
    };
    Some(Source::GitHub { owner: owner.into(), repo, reference, path: sub })
}

/// `owner/repo` written on its own, as people do in posts ("bklit/bklit-ui").
fn bare_repo(word: &str) -> Option<Source> {
    let w = trim_url(word);
    let parts: Vec<&str> = w.split('/').collect();
    if parts.len() != 2 || w.contains('.') && !w.ends_with(".js") && !w.contains("-") && parts[1].contains('.') {
        return None;
    }
    let ok = |p: &str| !p.is_empty() && p.len() <= 39 && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.');
    (ok(parts[0]) && ok(parts[1]) && parts[0].chars().next().is_some_and(|c| c.is_ascii_alphanumeric()))
        .then(|| Source::GitHub { owner: parts[0].into(), repo: parts[1].into(), reference: None, path: None })
}

/// Every source in a post, in order, without repeats. Links (`http(s)://…`, `github.com/…`, bare
/// domains such as `bklit.com`) always count; `owner/repo` counts on its own line, or right after
/// the word "github" — so "4. shadcn/ui" in a list of sites is a name, not a repo.
pub fn extract_links(text: &str) -> Vec<Source> {
    let mut out: Vec<Source> = Vec::new();
    let push = |s: Source, out: &mut Vec<Source>| {
        if !out.contains(&s) {
            out.push(s);
        }
    };
    let lines: Vec<&str> = text.lines().collect();
    let has_link = |l: &str| l.split_whitespace().any(|w| {
        let w = w.to_ascii_lowercase();
        w.starts_with("http://") || w.starts_with("https://") || w.starts_with("github.com/")
    });
    for (li, line) in lines.iter().enumerate() {
        let words: Vec<&str> = line.split_whitespace().collect();
        let mut found_link = false;
        for (i, w) in words.iter().enumerate() {
            let w = w.trim_start_matches(['(', '[', '<', '"', '\'']);
            let lw = w.to_ascii_lowercase();
            let is_link = lw.starts_with("http://") || lw.starts_with("https://") || lw.starts_with("github.com/") || lw.starts_with("www.");
            let is_domain = !is_link && !lw.contains('/') && lw.contains('.') && parse(w).is_some() && !lw.ends_with(".md") && !lw.ends_with(".js") && !lw.ends_with(".ts");
            if is_link || is_domain {
                if let Some(s) = parse(w) {
                    push(s, &mut out);
                    found_link = true;
                }
                continue;
            }
            let after_github = i > 0 && words[i - 1].to_ascii_lowercase().trim_end_matches(':').ends_with("github");
            if after_github {
                if let Some(s) = bare_repo(w) {
                    push(s, &mut out);
                    found_link = true;
                }
            }
        }
        // A line that is just `owner/repo` (maybe numbered: "3. owner/repo") — unless the next
        // line is a link, which makes it that link's label ("4. shadcn/ui" above ui.shadcn.com).
        let labels_next = lines[li + 1..].iter().find(|l| !l.trim().is_empty()).is_some_and(|l| has_link(l));
        if !found_link && !labels_next {
            let core: Vec<&str> = words.iter().copied().filter(|w| !w.trim_end_matches(['.', ')']).chars().all(|c| c.is_ascii_digit()) && *w != "-" && *w != "*").collect();
            if core.len() == 1 {
                if let Some(s) = bare_repo(core[0]) {
                    push(s, &mut out);
                }
            }
        }
    }
    out
}

/// A source's files, in memory. Paths are `/`-separated and relative to the repo's root (or to
/// the path the source named).
#[derive(Debug, Clone, Default)]
pub struct Tree {
    pub label: String,
    pub commit: Option<String>,
    pub files: BTreeMap<String, Vec<u8>>,
    /// The page's HTML when the source was a web page (links and demo URLs are read from it).
    pub page: Option<String>,
    /// Files left out (too big, too many) — reported, never silent.
    pub skipped: Vec<String>,
}

impl Tree {
    pub fn text(&self, path: &str) -> Option<String> {
        self.files.get(path).map(|b| String::from_utf8_lossy(b).into_owned())
    }
}

fn skip_path(p: &str) -> bool {
    p.split('/').any(|part| matches!(part, "node_modules" | ".git" | ".next" | "dist" | ".turbo" | ".cache" | "__MACOSX"))
}

/// Reads a zip into a tree. GitHub's archives put everything under one `<repo>-<ref>/` folder,
/// which is stripped; `sub` keeps only that folder (and makes it the root).
pub fn tree_from_zip(bytes: &[u8], sub: Option<&str>) -> Result<Tree, String> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| format!("not a zip: {e}"))?;
    if zip.len() > MAX_FILES * 4 {
        return Err(format!("the archive has {} entries; the library reads at most {MAX_FILES} files from one source. Point at a folder in it (…/tree/<branch>/<folder>).", zip.len()));
    }
    let commit = std::str::from_utf8(zip.comment()).ok().map(str::trim).filter(|c| c.len() == 40 && c.chars().all(|c| c.is_ascii_hexdigit())).map(str::to_owned);
    let names: Vec<String> = zip.file_names().filter_map(|n| n.ok().map(|n| n.into_owned())).collect();
    let top = names.first().and_then(|n| n.split('/').next()).map(str::to_owned).unwrap_or_default();
    let single_top = !top.is_empty() && names.iter().all(|n| n.starts_with(&format!("{top}/")) || *n == top);
    let sub = sub.map(|s| s.trim_matches('/').to_owned()).filter(|s| !s.is_empty());
    let mut t = Tree { commit, ..Tree::default() };
    for i in 0..zip.len() {
        let mut f = zip.by_index(i).map_err(|e| e.to_string())?;
        if f.is_dir() {
            continue;
        }
        let mut name = f.name().map_err(|e| e.to_string())?.replace('\\', "/");
        if single_top {
            name = name.splitn(2, '/').nth(1).unwrap_or("").to_owned();
        }
        if let Some(s) = &sub {
            match name.strip_prefix(&format!("{s}/")) {
                Some(rest) => name = rest.to_owned(),
                None if name == *s => name = name.rsplit('/').next().unwrap_or(&name).to_owned(),
                None => continue,
            }
        }
        if name.is_empty() || skip_path(&name) || super::safe_rel(&name).is_none() {
            continue;
        }
        if f.size() as usize > MAX_FILE {
            t.skipped.push(format!("{name} ({} MB)", f.size() / (1024 * 1024)));
            continue;
        }
        if t.files.len() >= MAX_FILES {
            return Err(format!("more than {MAX_FILES} files; point at a folder in the repo (…/tree/<branch>/<folder>)"));
        }
        let mut buf = Vec::with_capacity(f.size() as usize);
        f.read_to_end(&mut buf).map_err(|e| e.to_string())?;
        t.files.insert(name, buf);
    }
    if t.files.is_empty() {
        return Err(match sub {
            Some(s) => format!("nothing under {s} in that archive"),
            None => "the archive is empty".into(),
        });
    }
    Ok(t)
}

fn agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder().timeout_global(Some(timeout)).user_agent(crate::mcp::assets::USER_AGENT).build().into()
}

/// Downloads `url` (https only) up to `max` bytes. Returns the body and its content type.
pub fn download(url: &str, max: usize) -> Result<(Vec<u8>, Option<String>), String> {
    if !url.starts_with("https://") {
        return Err("only https:// sources are allowed".into());
    }
    let resp = agent(Duration::from_secs(150)).get(url).call().map_err(|e| format!("could not fetch {url}: {e}"))?;
    let ct = resp.headers().get("content-type").and_then(|v| v.to_str().ok()).map(str::to_owned);
    let mut buf = Vec::new();
    resp.into_body().into_reader().take((max + 1) as u64).read_to_end(&mut buf).map_err(|e| format!("reading {url}: {e}"))?;
    if buf.len() > max {
        return Err(format!("{url} is over {} MB; point at a folder or a release file instead", max / (1024 * 1024)));
    }
    Ok((buf, ct))
}

fn cache() -> &'static Mutex<HashMap<Source, (Instant, Arc<Tree>)>> {
    static C: OnceLock<Mutex<HashMap<Source, (Instant, Arc<Tree>)>>> = OnceLock::new();
    C.get_or_init(Default::default)
}

/// The source's files. GitHub sources come from codeload as one zip; a URL to a zip is read the
/// same way; any other URL is one file (a page keeps its HTML in `page`). Cached ten minutes.
pub fn fetch(src: &Source) -> Result<Arc<Tree>, String> {
    if let Some((at, t)) = cache().lock().unwrap_or_else(|e| e.into_inner()).get(src) {
        if at.elapsed() < Duration::from_secs(600) {
            return Ok(t.clone());
        }
    }
    let tree = match src {
        Source::GitHub { owner, repo, reference, path } => {
            let r = reference.as_deref().unwrap_or("HEAD");
            let url = format!("https://codeload.github.com/{owner}/{repo}/zip/{r}");
            let (bytes, _) = download(&url, MAX_DOWNLOAD).map_err(|e| {
                if e.contains("404") { format!("github.com/{owner}/{repo} was not found (private, renamed, or the branch {r} does not exist)") } else { e }
            })?;
            let mut t = match tree_from_zip(&bytes, path.as_deref()) {
                Ok(t) => t,
                // A blob path names one file, which the zip holds under its folder.
                Err(e) if path.is_some() => {
                    let p = path.as_deref().unwrap_or_default();
                    let (dir, file) = p.rsplit_once('/').unwrap_or(("", p));
                    let mut t = tree_from_zip(&bytes, (!dir.is_empty()).then_some(dir)).map_err(|_| e.clone())?;
                    t.files.retain(|k, _| k == file);
                    if t.files.is_empty() {
                        return Err(e);
                    }
                    t
                }
                Err(e) => return Err(e),
            };
            t.label = src.label();
            t
        }
        Source::Url(url) => {
            let (bytes, ct) = download(url, MAX_DOWNLOAD)?;
            let is_zip = bytes.starts_with(b"PK\x03\x04");
            let mut t = if is_zip {
                tree_from_zip(&bytes, None)?
            } else {
                let name = url.split(['?', '#']).next().unwrap_or(url).rsplit('/').next().filter(|n| n.contains('.')).unwrap_or("index.html").to_owned();
                let html = ct.as_deref().is_some_and(|c| c.contains("html")) || name.ends_with(".html");
                let mut t = Tree::default();
                if html {
                    t.page = Some(String::from_utf8_lossy(&bytes).into_owned());
                }
                t.files.insert(name, bytes);
                t
            };
            t.label = url.clone();
            t
        }
    };
    let tree = Arc::new(tree);
    let mut c = cache().lock().unwrap_or_else(|e| e.into_inner());
    if c.len() >= 4 {
        if let Some(oldest) = c.iter().min_by_key(|(_, (at, _))| *at).map(|(k, _)| k.clone()) {
            c.remove(&oldest);
        }
    }
    c.insert(src.clone(), (Instant::now(), tree.clone()));
    Ok(tree)
}

#[cfg(test)]
pub(crate) fn zip_of(files: &[(&str, &[u8])]) -> Vec<u8> {
    use std::io::Write;
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut z = zip::ZipWriter::new(&mut buf);
        let opts: zip::write::SimpleFileOptions = zip::write::SimpleFileOptions::default();
        for (name, data) in files {
            z.start_file(*name, opts).unwrap();
            z.write_all(data).unwrap();
        }
        z.finish().unwrap();
    }
    buf.into_inner()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gh(owner: &str, repo: &str, r: Option<&str>, p: Option<&str>) -> Source {
        Source::GitHub { owner: owner.into(), repo: repo.into(), reference: r.map(Into::into), path: p.map(Into::into) }
    }

    #[test]
    fn parses_every_shape() {
        assert_eq!(parse("https://github.com/bklit/bklit-ui"), Some(gh("bklit", "bklit-ui", None, None)));
        assert_eq!(parse("github.com/bklit/bklit-ui.git"), Some(gh("bklit", "bklit-ui", None, None)));
        assert_eq!(parse("https://github.com/ibelick/skills/tree/main/skills/extract-taste"), Some(gh("ibelick", "skills", Some("main"), Some("skills/extract-taste"))));
        assert_eq!(parse("https://github.com/x/y/blob/main/SKILL.md"), Some(gh("x", "y", Some("main"), Some("SKILL.md"))));
        assert_eq!(parse("https://raw.githubusercontent.com/x/y/main/a/SKILL.md"), Some(gh("x", "y", Some("main"), Some("a/SKILL.md"))));
        assert_eq!(parse("http://tidydesign.co"), Some(Source::Url("https://tidydesign.co".into())));
        assert_eq!(parse("bklit.com"), Some(Source::Url("https://bklit.com".into())));
        assert_eq!(parse("https://ui.shadcn.com/docs/components/button."), Some(Source::Url("https://ui.shadcn.com/docs/components/button".into())));
        assert_eq!(parse("ftp://x.com"), None);
        assert_eq!(parse("https://github.com/topics/design"), None);
        assert_eq!(parse("hello"), None);
    }

    #[test]
    fn pulls_links_out_of_a_post() {
        let post = "Open Source for Designers\n\n7 free, open source tools worth keeping close.\nDesign canvas, UI kit, shaders, motion, fonts, diagrams and video.\n\n1. http://tidydesign.co\n2. http://sesamaui.zihni.design\n3. http://misery.co/shaderpad\n4. http://motioncanvas.io\n5. http://glyphrstudio.com\n6. http://drawio.com\n7. http://hyperframes.studio\n\nWhat did I miss ?";
        let got: Vec<String> = extract_links(post).iter().map(Source::label).collect();
        assert_eq!(got, ["https://tidydesign.co", "https://sesamaui.zihni.design", "https://misery.co/shaderpad", "https://motioncanvas.io", "https://glyphrstudio.com", "https://drawio.com", "https://hyperframes.studio"]);
    }

    #[test]
    fn names_in_a_list_are_not_repos() {
        let post = "The 10 UI libraries\n\n1. Libraries. dev\nhttp://libraries.dev\n\n4. shadcn/ui\nhttp://ui.shadcn.com\n\nInstall: github bklit/bklit-ui\nhardbeat920/monocode\n";
        let got: Vec<String> = extract_links(post).iter().map(Source::label).collect();
        assert_eq!(got, ["https://libraries.dev", "https://ui.shadcn.com", "https://github.com/bklit/bklit-ui", "https://github.com/hardbeat920/monocode"]);
    }

    #[test]
    fn a_github_zip_loses_its_top_folder() {
        let z = zip_of(&[("repo-main/README.md", b"# r"), ("repo-main/skills/a/SKILL.md", b"---\nname: a\n---"), ("repo-main/node_modules/x/index.js", b"x")]);
        let t = tree_from_zip(&z, None).unwrap();
        assert_eq!(t.files.keys().collect::<Vec<_>>(), ["README.md", "skills/a/SKILL.md"]);
        let t = tree_from_zip(&z, Some("skills/a")).unwrap();
        assert_eq!(t.files.keys().collect::<Vec<_>>(), ["SKILL.md"]);
        assert!(tree_from_zip(&z, Some("nope")).unwrap_err().contains("nothing under nope"));
    }

    #[test]
    fn too_many_files_names_the_cap() {
        let names: Vec<String> = (0..MAX_FILES + 1).map(|i| format!("r-main/f{i}.svg")).collect();
        let files: Vec<(&str, &[u8])> = names.iter().map(|n| (n.as_str(), b"<svg/>".as_slice())).collect();
        let e = tree_from_zip(&zip_of(&files), None).unwrap_err();
        assert!(e.contains(&MAX_FILES.to_string()), "{e}");
    }
}
