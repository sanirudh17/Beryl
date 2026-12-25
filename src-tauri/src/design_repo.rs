// SPDX-License-Identifier: AGPL-3.0-only
//! Designs in Git (D-250): a project's frames as readable HTML files in the linked repo, under
//! `design/<project>/`, and any branch's version of them beside the canvas as pictures.
//!
//! One file per frame, one element per line, so a commit's diff reads like the change. Git itself
//! is only read here (`show`, `ls-tree`, `for-each-ref`): Beryl never stages or commits.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use beryl_core::html::SerializeOpts;
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{AppHandle, Manager};

use crate::documents::Workspace;
use crate::mcp::{assets, frame};

type Ws<'a> = tauri::State<'a, Arc<Workspace>>;

/// Compared with the files on disk rather than a commit.
pub(crate) const SAVED: &str = "saved";
const MARK: &str = "<!--beryl-frame ";

/// The first line of a frame's file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Head {
    pub id: String,
    pub name: String,
    pub page: String,
    pub w: f64,
    pub h: f64,
}

/// `design.json`: whose folder it is, and the files Beryl wrote there (all it may delete).
#[derive(Debug, Default, Serialize, Deserialize)]
pub(crate) struct Manifest {
    pub project: String,
    pub name: String,
    pub files: Vec<String>,
}

pub(crate) fn slug(s: &str) -> String {
    let mut out = String::new();
    for c in s.to_lowercase().chars().take(48) {
        if c.is_alphanumeric() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    let out = out.trim_end_matches('-');
    if out.is_empty() { "untitled".into() } else { out.into() }
}

/// One element per line without changing what renders: the line break goes inside the start tag,
/// before its `>`, where HTML ignores it.
fn lines(html: &str) -> String {
    let mut out = String::with_capacity(html.len() + html.len() / 20);
    let (mut tag, mut quote) = (false, None);
    let mut it = html.chars().peekable();
    while let Some(c) = it.next() {
        match (tag, quote) {
            (false, _) if c == '<' && it.peek().is_some_and(char::is_ascii_alphabetic) => tag = true,
            (true, None) if c == '"' || c == '\'' => quote = Some(c),
            (true, Some(q)) if c == q => quote = None,
            (true, None) if c == '>' => {
                tag = false;
                if !out.ends_with('/') {
                    out.push('\n');
                }
            }
            _ => {}
        }
        out.push(c);
    }
    out
}

fn file(head: &Head, css: &str, body: &str) -> String {
    // `--` would end the comment early.
    let json = serde_json::to_string(head).unwrap_or_default().replace("--", "-\\u002d");
    format!("{MARK}{json}-->\n<!doctype html><meta charset=\"utf-8\"><link rel=\"stylesheet\" href=\"../design.css\">\n<style>{css}</style>\n{}\n", lines(body))
}

/// A frame's file taken apart: its head, its own CSS and its layers.
pub(crate) fn read(text: &str) -> Option<(Head, String, String)> {
    let text = text.replace("\r\n", "\n");
    let (json, rest) = text.strip_prefix(MARK)?.split_once("-->\n")?;
    let (_, rest) = rest.split_once("<style>")?;
    let (css, body) = rest.split_once("</style>\n")?;
    Some((serde_json::from_str(json).ok()?, css.to_owned(), body.trim_end().to_owned()))
}

/// The design as files, by path inside its folder.
pub(crate) struct Design {
    pub folder: String,
    pub files: BTreeMap<String, String>,
    pub pictures: Vec<String>,
    pub dir: PathBuf,
    pub id: String,
    pub name: String,
}

/// The pictures some files use.
pub(crate) fn pictures<'a>(texts: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let re = regex::Regex::new(r"beryl-asset:([A-Za-z0-9._-]+)").unwrap_or_else(|_| unreachable!());
    let mut out: Vec<String> = texts.into_iter().flat_map(|t| re.captures_iter(t).map(|c| c[1].to_owned()).collect::<Vec<_>>()).collect();
    out.sort();
    out.dedup();
    out
}

/// A frame as a file: its path in the folder and its text.
pub(crate) fn frame_file(pg: &beryl_core::page::Page, page: &str, id: &str, tokens: &[beryl_core::design::Token]) -> Option<(String, String)> {
    let node = pg.node(id)?;
    let b = node.frame?;
    let nodes: Vec<_> = pg.subtree(id).into_iter().filter_map(|i| pg.node(&i).map(|n| (i, n))).collect();
    let css = format!(
        "{}{}",
        beryl_core::motion::responsive_css(nodes.iter().map(|(i, n)| (i.as_str(), n.link.as_slice()))),
        beryl_core::material::css(nodes.iter().filter(|(_, n)| !n.mat.is_empty()).map(|(i, n)| (i.as_str(), n.mat.as_slice())), tokens)
    );
    let name = node.name.clone().unwrap_or_else(|| "Frame".into());
    let head = Head { id: id.to_owned(), name: name.clone(), page: page.to_owned(), w: b.w, h: b.h };
    Some((format!("{}/{}-{id}.html", slug(page), slug(&name)), file(&head, &css, &pg.html(id, SerializeOpts { meta: true }))))
}

pub(crate) fn design(ws: &Workspace, project: &str) -> Result<Design, String> {
    ws.with(project, |p| {
        let info = p.info();
        let drafts: Vec<String> = p.drafts().into_iter().map(|d| d.page).collect();
        let tokens = p.tokens();
        let mut files = BTreeMap::new();
        files.insert("design.css".to_owned(), p.design_css().replace('}', "}\n"));
        let mut all = String::new();
        for page in p.pages().into_iter().filter(|x| !drafts.contains(&x.id)) {
            let pg = p.page(&page.id)?;
            for id in pg.frames() {
                let Some((rel, text)) = frame_file(pg, &page.name, &id, &tokens) else { continue };
                all.push_str(&text);
                files.insert(rel, text);
            }
        }
        let pictures = pictures([all.as_str()]);
        Ok(Design { folder: format!("design/{}", slug(&info.name)), files, pictures, dir: PathBuf::from(info.path), id: info.id, name: info.name })
    })
}

fn git(root: &Path, args: &[&str]) -> Result<String, String> {
    let mut cmd = std::process::Command::new("git");
    cmd.arg("-C").arg(root).args(args).stdin(std::process::Stdio::null()).env("GIT_TERMINAL_PROMPT", "0");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd.output().map_err(|_| "Git was not found on this computer".to_owned())?;
    if !out.status.success() {
        let e = String::from_utf8_lossy(&out.stderr);
        return Err(e.lines().next().unwrap_or("git failed").trim().chars().take(200).collect());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The branches (and the current commit) a design can be compared with.
fn refs(root: &Path) -> Vec<String> {
    let list = git(root, &["for-each-ref", "--sort=-committerdate", "--count=60", "--format=%(refname:short)", "refs/heads", "refs/remotes"]).unwrap_or_default();
    list.lines().map(str::trim).filter(|r| !r.is_empty() && !r.ends_with("/HEAD")).map(str::to_owned).collect()
}

/// The commits that changed the design, on the branch checked out now.
fn commits(root: &Path, folder: &str) -> Vec<DesignCommit> {
    let list = git(root, &["log", "--max-count=50", "--format=%H%x1f%s%x1f%cr", "--", folder]).unwrap_or_default();
    let row = |l: &str| {
        let mut f = l.split('\u{1f}');
        Some(DesignCommit { id: f.next()?.to_owned(), subject: f.next()?.chars().take(140).collect(), when: f.next()?.to_owned() })
    };
    list.lines().filter_map(row).collect()
}

/// A full or short commit id: nothing else reaches Git as one.
fn is_commit(s: &str) -> bool {
    (7..=64).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The design's files in `against`: a commit, a branch, `HEAD`, or the saved files on disk.
fn version(root: &Path, folder: &str, against: &str) -> Result<BTreeMap<String, String>, String> {
    let mut out = BTreeMap::new();
    if against == SAVED {
        let base = root.join(folder);
        let text = std::fs::read_to_string(base.join("design.json")).unwrap_or_default();
        let m: Manifest = serde_json::from_str(&text).unwrap_or_default();
        for f in m.files.iter().filter(|f| inside(f)) {
            if let Ok(t) = std::fs::read_to_string(base.join(f)) {
                out.insert(f.clone(), t.replace("\r\n", "\n"));
            }
        }
        return Ok(out);
    }
    if against != "HEAD" && !is_commit(against) && !refs(root).iter().any(|r| r == against) {
        return Err(format!("{against} is not a branch or commit of this repo"));
    }
    let list = git(root, &["ls-tree", "-r", "-z", "--name-only", against, "--", folder])?;
    for path in list.split('\0').filter(|p| p.ends_with(".html") || p.ends_with("design.css")) {
        if let Some(rel) = path.strip_prefix(folder).map(|r| r.trim_start_matches('/')) {
            out.insert(rel.to_owned(), git(root, &["show", &format!("{against}:./{path}")])?.replace("\r\n", "\n"));
        }
    }
    Ok(out)
}

/// A path from the manifest that stays inside the design's folder.
pub(crate) fn inside(rel: &str) -> bool {
    !rel.is_empty() && !rel.contains(['\\', ':']) && rel.split('/').all(|p| !p.is_empty() && p != "." && p != "..")
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DesignRepo {
    /// The folder in the repo, `design/<project>`.
    pub folder: String,
    /// It has been saved there before.
    pub saved: bool,
    /// The branch checked out now; none when the folder is not in a Git repo.
    pub branch: Option<String>,
    /// Branches to compare with, latest first.
    pub refs: Vec<String>,
    /// Frames that differ from the saved files.
    pub unsaved: u32,
    /// Commits that changed this design, latest first.
    pub commits: Vec<DesignCommit>,
}

/// A commit that touched the design's folder.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DesignCommit {
    pub id: String,
    pub subject: String,
    /// "3 days ago".
    pub when: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DesignSaved {
    pub folder: String,
    pub written: u32,
    pub removed: u32,
}

/// A frame that is not the same in both places.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DesignChange {
    pub id: String,
    pub name: String,
    pub page: String,
    /// `added` (only on the canvas), `removed` (only there) or `changed`.
    pub status: String,
    pub w: f64,
}

fn compare(now: &BTreeMap<String, String>, then: &BTreeMap<String, String>) -> Vec<DesignChange> {
    let frames = |m: &BTreeMap<String, String>| -> BTreeMap<String, (Head, String)> {
        m.values().filter_map(|t| read(t).map(|(h, css, body)| (h.id.clone(), (h, format!("{css}{body}"))))).collect()
    };
    let (a, b) = (frames(now), frames(then));
    // A changed token changes every frame that uses it, so the shared CSS counts too.
    let css = now.get("design.css") != then.get("design.css");
    let row = |h: &Head, status: &str| DesignChange { id: h.id.clone(), name: h.name.clone(), page: h.page.clone(), status: status.into(), w: h.w };
    let mut out = Vec::new();
    for (id, (h, text)) in &a {
        match b.get(id) {
            None => out.push(row(h, "added")),
            Some((o, was)) if text != was || h != o || (css && text.contains("var(--")) => out.push(row(h, "changed")),
            Some(_) => {}
        }
    }
    out.extend(b.iter().filter(|(id, _)| !a.contains_key(*id)).map(|(_, (h, _))| row(h, "removed")));
    out.sort_by(|x, y| (&x.page, &x.name).cmp(&(&y.page, &y.name)));
    out
}

pub fn status(ws: &Workspace, project: &str) -> Result<DesignRepo, String> {
    let root = PathBuf::from(crate::repo::linked(ws, project)?.path);
    let d = design(ws, project)?;
    let saved = version(&root, &d.folder, SAVED)?;
    Ok(DesignRepo {
        branch: git(&root, &["rev-parse", "--abbrev-ref", "HEAD"]).ok().map(|b| b.trim().to_owned()),
        refs: refs(&root),
        commits: commits(&root, &d.folder),
        unsaved: compare(&d.files, &saved).len() as u32,
        saved: !saved.is_empty(),
        folder: d.folder,
    })
}

pub fn changes(ws: &Workspace, project: &str, against: &str) -> Result<Vec<DesignChange>, String> {
    let root = PathBuf::from(crate::repo::linked(ws, project)?.path);
    let d = design(ws, project)?;
    Ok(compare(&d.files, &version(&root, &d.folder, against)?))
}

/// Writes the design into the repo. The folder is Beryl's once it holds this project's
/// `design.json`; another folder of that name is never written over.
pub fn save(ws: &Workspace, project: &str) -> Result<DesignSaved, String> {
    let root = PathBuf::from(crate::repo::linked(ws, project)?.path);
    let d = design(ws, project)?;
    write(&root, &d)
}

pub(crate) fn write(root: &Path, d: &Design) -> Result<DesignSaved, String> {
    let io = |e: std::io::Error| e.to_string();
    let manifest = beryl_core::repo::writable(root, &format!("{}/design.json", d.folder))?;
    let base = manifest.parent().map(Path::to_path_buf).unwrap_or_default();
    let old: Manifest = match std::fs::read_to_string(&manifest) {
        Ok(t) => serde_json::from_str(&t).map_err(|_| format!("{}/design.json is not one of Beryl's", d.folder))?,
        Err(_) if base.is_dir() && std::fs::read_dir(&base).map_err(io)?.next().is_some() => {
            return Err(format!("{} already holds other files. Rename the project, or move them", d.folder));
        }
        Err(_) => Manifest::default(),
    };
    if !old.project.is_empty() && old.project != d.id {
        return Err(format!("{} belongs to another Beryl project named {}", d.folder, old.name));
    }
    let (mut written, mut removed) = (0, 0);
    let mut put = |rel: &str, bytes: &[u8]| -> Result<(), String> {
        let to = beryl_core::repo::writable(root, &format!("{}/{rel}", d.folder))?;
        if std::fs::read(&to).is_ok_and(|b| b == bytes || (!rel.starts_with("assets/") && String::from_utf8_lossy(&b).replace("\r\n", "\n").as_bytes() == bytes)) {
            return Ok(());
        }
        if let Some(p) = to.parent() {
            std::fs::create_dir_all(p).map_err(io)?;
        }
        std::fs::write(&to, bytes).map_err(|e| format!("could not write {rel}: {e}"))?;
        written += 1;
        Ok(())
    };
    let mut files: Vec<String> = Vec::new();
    for (rel, text) in &d.files {
        put(rel, text.as_bytes())?;
        files.push(rel.clone());
    }
    for name in &d.pictures {
        if let Ok(b) = std::fs::read(d.dir.join("assets").join(name)) {
            put(&format!("assets/{name}"), &b)?;
            files.push(format!("assets/{name}"));
        }
    }
    for gone in old.files.iter().filter(|f| inside(f) && !files.contains(f)) {
        let to = beryl_core::repo::writable(root, &format!("{}/{gone}", d.folder))?;
        if std::fs::remove_file(to).is_ok() {
            removed += 1;
        }
    }
    let m = Manifest { project: d.id.clone(), name: d.name.clone(), files };
    put("design.json", format!("{}\n", serde_json::to_string_pretty(&m).map_err(|e| e.to_string())?).as_bytes())?;
    Ok(DesignSaved { folder: d.folder.clone(), written, removed })
}

/// One frame of a version: its head, the CSS it needs and its layers.
fn frame_in(ws: &Workspace, project: &str, against: &str, id: &str) -> Result<(Head, String, String, PathBuf), String> {
    let root = PathBuf::from(crate::repo::linked(ws, project)?.path);
    let d = design(ws, project)?;
    let v = version(&root, &d.folder, against)?;
    let (head, css, body) = v.values().filter_map(|t| read(t)).find(|(h, ..)| h.id == id).ok_or("that frame is not in this version")?;
    Ok((head, format!("{}{css}", v.get("design.css").cloned().unwrap_or_default()), body, d.dir))
}

/// A frame from the repo, to place beside the current one.
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DesignFrame {
    pub name: String,
    pub html: String,
    pub w: f64,
    pub h: f64,
}

#[tauri::command]
#[specta::specta]
pub async fn design_repo_status(app: AppHandle, project: String) -> Result<DesignRepo, String> {
    off(app, move |ws| status(ws, &project)).await
}

#[tauri::command]
#[specta::specta]
pub async fn design_repo_save(app: AppHandle, project: String) -> Result<DesignSaved, String> {
    off(app, move |ws| save(ws, &project)).await
}

#[tauri::command]
#[specta::specta]
pub async fn design_repo_compare(app: AppHandle, project: String, against: String) -> Result<Vec<DesignChange>, String> {
    off(app, move |ws| changes(ws, &project, &against)).await
}

#[tauri::command]
#[specta::specta]
pub async fn design_repo_frame(app: AppHandle, project: String, against: String, id: String) -> Result<DesignFrame, String> {
    off(app, move |ws| frame_in(ws, &project, &against, &id).map(|(h, _, html, _)| DesignFrame { name: h.name, html, w: h.w, h: h.h })).await
}

/// The page that holds a frame on the canvas now.
#[tauri::command]
#[specta::specta]
pub fn design_repo_page(ws: Ws<'_>, project: String, id: String) -> Result<Option<String>, String> {
    ws.with(&project, |p| {
        let drafts: Vec<String> = p.drafts().into_iter().map(|d| d.page).collect();
        for page in p.pages().into_iter().filter(|x| !drafts.contains(&x.id)) {
            if p.page(&page.id)?.node(&id).is_some() {
                return Ok(Some(page.id));
            }
        }
        Ok(None)
    })
}

/// A frame of a version as a PNG, drawn like the canvas draws it.
#[tauri::command]
#[specta::specta]
pub async fn design_repo_picture(app: AppHandle, project: String, against: String, id: String, scale: f64) -> Result<Vec<u8>, String> {
    let (head, css, body, dir) = off(app.clone(), move |ws| frame_in(ws, &project, &against, &id)).await?;
    // Anyone who can push may have edited the file. The page's policy stops scripts, frames and
    // the network; these tags could still take it elsewhere.
    let bad = regex::Regex::new(r"(?i)<\s*/?\s*(meta|base|link|iframe|object|embed|script|form)\b").unwrap_or_else(|_| unreachable!());
    let body = bad.replace_all(&body, "&lt;$1").into_owned();
    let css = css.replace("</", "<\\/");
    let body = assets::resolve_beryl_assets(&dir, &body);
    let html = frame::wrap(&app, &frame::font_faces(&app, &dir, &format!("{body} {css}")), &css, &body);
    crate::render::render_html(app, html, head.w.clamp(1.0, 8000.0), head.h.clamp(1.0, 16000.0), scale.clamp(0.25, 2.0)).await
}

/// Runs file and Git work off the UI thread.
async fn off<T: Send + 'static>(app: AppHandle, f: impl FnOnce(&Workspace) -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(move || f(&app.state::<Arc<Workspace>>())).await.map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn head(id: &str) -> Head {
        Head { id: id.into(), name: "A -- B".into(), page: "Home".into(), w: 400.0, h: 300.0 }
    }

    #[test]
    fn a_frame_file_reads_back_and_has_a_line_per_element() {
        let body = r#"<div title="a > b"><p>One <b>two</b></p><img src="x"></div>"#;
        let text = file(&head("f1"), ".x{color:red}", body);
        assert!(text.lines().next().is_some_and(|l| l.matches("--").count() == 2), "the name cannot end the comment: {text}");
        let (h, css, got) = read(&text).unwrap();
        assert_eq!((h, css.as_str()), (head("f1"), ".x{color:red}"));
        assert_eq!(got.replace("\n>", ">"), body, "only line breaks inside tags were added");
        assert_eq!(got.lines().count(), 5);
        assert!(read("<p>someone else's</p>").is_none());
        // Git may check files out with Windows line endings.
        assert_eq!(read(&text.replace('\n', "\r\n")).unwrap().2, got);
    }

    #[test]
    fn compares_by_frame_id_and_shared_tokens() {
        let f = |id: &str, body: &str| (format!("home/{id}.html"), file(&head(id), "", body));
        let then: BTreeMap<_, _> = [f("same", "<p>x</p>"), f("tok", "<p style=\"color:var(--ink)\">x</p>"), f("gone", "<p>x</p>"), f("edit", "<p>x</p>"), ("design.css".into(), "a".into())].into();
        let now: BTreeMap<_, _> = [f("same", "<p>x</p>"), f("tok", "<p style=\"color:var(--ink)\">x</p>"), f("new", "<p>x</p>"), f("edit", "<p>y</p>"), ("design.css".into(), "b".into())].into();
        let mut got: Vec<(String, String)> = compare(&now, &then).into_iter().map(|c| (c.id, c.status)).collect();
        got.sort();
        let want = [("edit", "changed"), ("gone", "removed"), ("new", "added"), ("tok", "changed")].map(|(a, b)| (a.to_owned(), b.to_owned()));
        assert_eq!(got, want);
    }

    #[test]
    fn saves_removes_only_its_own_and_reads_a_branch() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let mut d = Design {
            folder: "design/site".into(),
            files: [("home/a-a1.html".to_owned(), file(&head("a1"), "", "<p>one</p>")), ("design.css".to_owned(), ":root{}".to_owned())].into(),
            pictures: vec![],
            dir: root.join("project"),
            id: "p1".into(),
            name: "Site".into(),
        };
        assert_eq!(write(root, &d).unwrap().written, 3);
        assert_eq!(write(root, &d).unwrap().written, 0, "nothing changed, nothing written");
        let has_git = git(root, &["init", "-q", "-b", "main"]).is_ok();
        if has_git {
            git(root, &["add", "-A"]).unwrap();
            git(root, &["-c", "user.name=t", "-c", "user.email=t@example.com", "-c", "commit.gpgsign=false", "commit", "-qm", "one"]).unwrap();
        }
        std::fs::write(root.join("design/site/notes.md"), "mine").unwrap();
        d.files.remove("home/a-a1.html");
        d.files.insert("home/b-b1.html".into(), file(&head("b1"), "", "<p>two</p>"));
        let r = write(root, &d).unwrap();
        assert_eq!(r.removed, 1);
        assert!(root.join("design/site/notes.md").exists(), "a file Beryl did not write stays");
        if has_git {
            let main = version(root, "design/site", "main").unwrap();
            assert!(main.contains_key("home/a-a1.html") && main.contains_key("design.css"), "{:?}", main.keys());
            assert_eq!(compare(&d.files, &main).len(), 2);
            let log = commits(root, "design/site");
            assert_eq!((log.len(), log[0].subject.as_str()), (1, "one"));
            assert_eq!(version(root, "design/site", &log[0].id).unwrap(), main, "a commit reads like a branch");
            assert!(version(root, "design/site", "--output=x").is_err() && version(root, "design/site", "HEAD~1").is_err());
            assert!(version(root, "design/site", "--output=x").is_err(), "only a listed branch reaches git");
        }
        d.id = "p2".into();
        assert!(write(root, &d).is_err(), "another project's folder");
        d.folder = "design/other".into();
        std::fs::create_dir_all(root.join("design/other")).unwrap();
        std::fs::write(root.join("design/other/logo.txt"), "x").unwrap();
        assert!(write(root, &d).is_err(), "someone else's folder");
    }

    #[test]
    fn paths_stay_inside() {
        assert!(inside("home/a.html"));
        for bad in ["", "../a", "a//b", "C:/x", "a\\..\\b", "/x"] {
            assert!(!inside(bad), "{bad}");
        }
        assert_eq!(slug("  Landing — v2! "), "landing-v2");
        assert_eq!(slug("!!!"), "untitled");
    }
}
