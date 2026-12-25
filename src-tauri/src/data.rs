// SPDX-License-Identifier: AGPL-3.0-only
//! Data for designs (D-266): rows from a CSV, Excel or JSON file, or from an address that answers
//! with one, ready for `Project::fill`. Reading only; nothing is ever sent back.

use std::collections::BTreeMap;
use std::io::{Cursor, Read};
use std::path::Path;
use std::sync::{Arc, LazyLock};

use beryl_core::fill::{MOST_ROWS, Row};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use specta::Type;
use tauri::{AppHandle, Manager};

use crate::documents::{LOCAL_USER, Workspace};
use crate::mcp::assets;

const MAX_BYTES: usize = 20 * 1024 * 1024;
const MAX_FIELDS: usize = 100;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, Type)]
pub struct Table {
    pub fields: Vec<String>,
    pub rows: Vec<BTreeMap<String, String>>,
    /// Every row the source has; `rows` holds at most as many as a fill takes.
    pub total: u32,
}

/// Where rows come from, kept on the first row's layer so they can be read again.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, Type)]
pub struct Source {
    /// A file path or an http(s) address.
    pub from: String,
    /// The sheet's name, or where the list sits in JSON (`data.items`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
}

fn table(head: Vec<String>, body: impl Iterator<Item = Vec<String>>) -> Table {
    let mut fields: Vec<String> = Vec::new();
    for (i, h) in head.into_iter().enumerate().take(MAX_FIELDS) {
        let h = h.trim().replace(['{', '}'], "");
        let h = if h.is_empty() { format!("column {}", i + 1) } else { h };
        fields.push(if fields.contains(&h) { format!("{h} {}", i + 1) } else { h });
    }
    let (mut rows, mut total) = (Vec::new(), 0);
    for r in body.filter(|r| r.iter().any(|c| !c.trim().is_empty())) {
        total += 1;
        if rows.len() < MOST_ROWS {
            rows.push(fields.iter().cloned().zip(r.into_iter().map(|c| c.trim().to_owned())).collect());
        }
    }
    Table { fields, rows, total }
}

/// Comma, semicolon or tab separated text, quotes and line breaks inside them included.
fn csv(text: &str) -> Vec<Vec<String>> {
    let text = text.trim_start_matches('\u{feff}');
    let first = text.lines().next().unwrap_or_default();
    let sep = [',', ';', '\t'].into_iter().max_by_key(|s| (first.matches(*s).count(), *s == ',')).unwrap_or(',');
    let (mut rows, mut row, mut cell, mut quoted) = (vec![], vec![], String::new(), false);
    let mut it = text.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '"' if quoted && it.peek() == Some(&'"') => {
                cell.push('"');
                it.next();
            }
            '"' if quoted => quoted = false,
            '"' if cell.trim().is_empty() => {
                cell.clear();
                quoted = true;
            }
            c if c == sep && !quoted => row.push(std::mem::take(&mut cell)),
            '\r' if !quoted => {}
            '\n' if !quoted => {
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
            }
            c => cell.push(c),
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    rows
}

fn flat(prefix: &str, v: &Value, out: &mut Vec<(String, String)>) {
    let name = |k: &str| if prefix.is_empty() { k.to_owned() } else { format!("{prefix}.{k}") };
    let here = || if prefix.is_empty() { "value".to_owned() } else { prefix.to_owned() };
    match v {
        Value::Object(m) => m.iter().for_each(|(k, v)| flat(&name(k), v, out)),
        Value::Array(a) if a.iter().all(|x| !x.is_object() && !x.is_array()) => out.push((here(), a.iter().map(scalar).collect::<Vec<_>>().join(", "))),
        Value::Array(a) => a.iter().take(3).enumerate().for_each(|(i, v)| flat(&name(&i.to_string()), v, out)),
        v => out.push((here(), scalar(v))),
    }
}

fn scalar(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        v => v.to_string(),
    }
}

/// The nearest list of objects, looking level by level.
fn list_in(v: &Value) -> Option<&Vec<Value>> {
    let mut level = vec![v];
    for _ in 0..5 {
        if let Some(a) = level.iter().find_map(|v| v.as_array().filter(|a| a.first().is_some_and(Value::is_object))) {
            return Some(a);
        }
        level = level.into_iter().filter_map(Value::as_object).flat_map(|m| m.values()).collect();
    }
    None
}

/// Rows from JSON: a list of objects, found at `at` or wherever the first one is.
pub fn from_json(v: &Value, at: Option<&str>) -> Result<Table, String> {
    let list = match at.map(str::trim).filter(|a| !a.is_empty()) {
        Some(at) => {
            let found = at.split('.').filter(|k| !k.is_empty()).try_fold(v, |v, k| k.parse::<usize>().ok().and_then(|i| v.get(i)).or_else(|| v.get(k)));
            found.and_then(Value::as_array).ok_or_else(|| format!("there is no list at {at:?}"))?
        }
        None => list_in(v).or_else(|| v.as_array()).ok_or("this JSON has no list of rows; say where it is, e.g. data.items")?,
    };
    let mut fields: Vec<String> = Vec::new();
    let mut rows: Vec<Row> = Vec::new();
    for v in list.iter().take(MOST_ROWS) {
        let mut cells = Vec::new();
        flat("", v, &mut cells);
        for (k, _) in &cells {
            if !fields.contains(k) && fields.len() < MAX_FIELDS {
                fields.push(k.clone());
            }
        }
        rows.push(cells.into_iter().collect());
    }
    Ok(Table { fields, rows, total: list.len() as u32 })
}

// ---------- Excel ----------

macro_rules! re {
    ($n:ident, $p:expr) => {
        static $n: LazyLock<Regex> = LazyLock::new(|| Regex::new($p).expect("a valid pattern"));
    };
}
re!(ATTR, r#"([\w:]+)="([^"]*)""#);
re!(SI, r"(?s)<si\b[^>]*>(.*?)</si>|<si\s*/>");
re!(T, r"(?s)<t\b[^>]*?>(.*?)</t>");
re!(PHONETIC, r"(?s)<rPh\b.*?</rPh>");
re!(ROW, r"(?s)<row\b[^>]*?(?:/>|>(.*?)</row>)");
re!(CELL, r"(?s)<c\b([^>]*?)(?:/>|>(.*?)</c>)");
re!(V, r"(?s)<v\b[^>]*>(.*?)</v>");
re!(SHEET, r"<sheet\b[^>]*>");
re!(REL, r"<Relationship\b[^>]*>");
re!(NUMFMT, r"<numFmt\b[^>]*>");
re!(XFS, r"(?s)<cellXfs\b.*?</cellXfs>");
re!(XF, r"<xf\b[^>]*>");

fn attrs(tag: &str) -> BTreeMap<String, String> {
    ATTR.captures_iter(tag).map(|c| (c[1].to_owned(), unescape(&c[2]))).collect()
}

fn unescape(s: &str) -> String {
    if !s.contains('&') {
        return s.to_owned();
    }
    re!(NUM, r"&#(x?)([0-9a-fA-F]+);");
    let s = NUM.replace_all(s, |c: &regex::Captures| u32::from_str_radix(&c[2], if &c[1] == "x" { 16 } else { 10 }).ok().and_then(char::from_u32).map(String::from).unwrap_or_default());
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

fn runs(xml: &str) -> String {
    T.captures_iter(&PHONETIC.replace_all(xml, "")).map(|c| unescape(&c[1])).collect()
}

/// Excel's day number as a date (its 1900 calendar, false leap day and all).
fn date(n: f64) -> String {
    let z = n.floor() as i64 - 25569 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    let y = yoe + era * 400 + i64::from(m <= 2);
    let mins = (n.fract() * 1440.0).round() as i64;
    if mins == 0 { format!("{y:04}-{m:02}-{d:02}") } else { format!("{y:04}-{m:02}-{d:02} {:02}:{:02}", mins / 60, mins % 60) }
}

fn number(v: &str) -> String {
    // 0.1 + 0.2 as Excel stores it, shown as Excel shows it.
    v.parse::<f64>().map_or_else(|_| v.to_owned(), |n| format!("{}", (n * 1e10).round() / 1e10))
}

fn xlsx(bytes: &[u8], sheet: Option<&str>) -> Result<Vec<Vec<String>>, String> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| "this is not an Excel workbook (.xlsx)".to_owned())?;
    let mut part = |name: &str| -> Option<String> {
        let mut s = String::new();
        // A zip can claim to be small and unpack to anything.
        zip.by_name(name).ok()?.take(200 * 1024 * 1024).read_to_string(&mut s).ok()?;
        Some(s)
    };
    let book = part("xl/workbook.xml").ok_or("this is not an Excel workbook (.xlsx)")?;
    let sheets: Vec<BTreeMap<String, String>> = SHEET.find_iter(&book).map(|m| attrs(m.as_str())).collect();
    let name = |s: &BTreeMap<String, String>| s.get("name").cloned().unwrap_or_default();
    let pick = match sheet.map(str::trim).filter(|s| !s.is_empty()) {
        Some(want) => sheets.iter().find(|s| name(s).eq_ignore_ascii_case(want)).ok_or_else(|| format!("no sheet {want:?}; it has {}", sheets.iter().map(name).collect::<Vec<_>>().join(", ")))?,
        None => sheets.first().ok_or("the workbook has no sheets")?,
    };
    let rels = part("xl/_rels/workbook.xml.rels").unwrap_or_default();
    let target = REL.find_iter(&rels).map(|m| attrs(m.as_str())).find(|r| r.get("Id") == pick.get("r:id")).and_then(|r| r.get("Target").cloned()).unwrap_or_else(|| "worksheets/sheet1.xml".into());
    let target = target.strip_prefix('/').map_or_else(|| format!("xl/{target}"), str::to_owned);
    let shared: Vec<String> = part("xl/sharedStrings.xml").map(|s| SI.captures_iter(&s).map(|c| c.get(1).map(|m| runs(m.as_str())).unwrap_or_default()).collect()).unwrap_or_default();
    let styles = part("xl/styles.xml").unwrap_or_default();
    let custom: BTreeMap<String, String> = NUMFMT.find_iter(&styles).map(|m| attrs(m.as_str())).filter_map(|a| Some((a.get("numFmtId")?.clone(), a.get("formatCode")?.to_lowercase()))).collect();
    let dated: Vec<bool> = XFS
        .find(&styles)
        .map(|m| XF.find_iter(m.as_str()).map(|x| attrs(x.as_str()).remove("numFmtId").unwrap_or_default()).map(|id| matches!(id.as_str(), "14" | "15" | "16" | "17" | "22") || custom.get(&id).is_some_and(|f| f.contains("yy") || f.contains("d/") || f.contains("d-") || f.contains("dd"))).collect())
        .unwrap_or_default();
    let xml = part(&target).ok_or("the sheet could not be read")?;
    let mut rows = Vec::new();
    for r in ROW.captures_iter(&xml) {
        let mut row: Vec<String> = Vec::new();
        for c in r.get(1).map(|m| CELL.captures_iter(m.as_str())).into_iter().flatten() {
            let a = attrs(&c[1]);
            // Empty cells are left out of the file: the column's letters say where this one goes.
            let col = a.get("r").map(|r| r.bytes().take_while(u8::is_ascii_alphabetic).fold(0usize, |n, b| n * 26 + (b.to_ascii_uppercase() - b'A') as usize + 1)).filter(|n| *n > 0).map_or(row.len(), |n| n - 1);
            if col >= MAX_FIELDS {
                continue;
            }
            row.resize(row.len().max(col + 1), String::new());
            let inner = c.get(2).map_or("", |m| m.as_str());
            let v = V.captures(inner).map(|v| unescape(&v[1])).unwrap_or_default();
            row[col] = match a.get("t").map(String::as_str) {
                Some("s") => v.parse::<usize>().ok().and_then(|i| shared.get(i).cloned()).unwrap_or_default(),
                Some("inlineStr") => runs(inner),
                Some("b") => if v == "1" { "Yes".into() } else { "No".into() },
                Some("str" | "e") => v,
                _ if v.is_empty() => v,
                _ => match v.parse::<f64>() {
                    Ok(n) if a.get("s").and_then(|s| s.parse::<usize>().ok()).and_then(|s| dated.get(s)).copied().unwrap_or(false) => date(n),
                    _ => number(&v),
                },
            };
        }
        rows.push(row);
    }
    Ok(rows)
}

/// The rows in `bytes`, whatever they are.
pub fn parse(bytes: &[u8], at: Option<&str>) -> Result<Table, String> {
    let grid = if bytes.starts_with(b"PK") {
        xlsx(bytes, at)?
    } else if bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]) {
        return Err("this is an old Excel file (.xls); save it as .xlsx or CSV".into());
    } else {
        let text = String::from_utf8(bytes.to_vec()).unwrap_or_else(|e| e.into_bytes().iter().map(|b| *b as char).collect());
        let start = text.trim_start_matches('\u{feff}').trim_start();
        if start.starts_with('<') {
            return Err("this is a web page, not data; use the address of its CSV or JSON".into());
        }
        if start.starts_with(['[', '{']) {
            let v: Value = serde_json::from_str(start).map_err(|e| format!("this JSON cannot be read: {e}"))?;
            return from_json(&v, at);
        }
        csv(&text)
    };
    let mut rows = grid.into_iter().skip_while(|r| r.iter().all(|c| c.trim().is_empty()));
    let head = rows.next().ok_or("there is nothing in it")?;
    let t = table(head, rows);
    if t.rows.is_empty() { Err("it has a header but no rows".into()) } else { Ok(t) }
}

/// A Google Sheets link as its CSV; any other source as it is.
fn direct(from: &str) -> String {
    re!(SHEETS, r"^https://docs\.google\.com/spreadsheets/d/([\w-]+)");
    re!(GID, r"[#&?]gid=(\d+)");
    match SHEETS.captures(from) {
        Some(c) if !from.contains("/export") && !from.contains("/pub") => format!("https://docs.google.com/spreadsheets/d/{}/export?format=csv&gid={}", &c[1], GID.captures(from).map_or("0".into(), |g| g[1].to_owned())),
        _ => from.to_owned(),
    }
}

pub fn read(s: &Source) -> Result<Table, String> {
    let from = s.from.trim();
    let bytes = if assets::is_http_url(from) {
        assets::fetch_bytes(&direct(from), MAX_BYTES).map(|b| b.0)?
    } else {
        let p = Path::new(from);
        let size = std::fs::metadata(p).map_err(|e| format!("cannot read {from}: {e}"))?.len();
        if size as usize > MAX_BYTES {
            return Err("the file is over 20 MB".into());
        }
        std::fs::read(p).map_err(|e| format!("cannot read {from}: {e}"))?
    };
    let mut t = parse(&bytes, s.at.as_deref())?;
    if let Some(n) = s.limit {
        t.rows.truncate(n.max(1) as usize);
    }
    Ok(t)
}

/// What a fill did.
#[derive(Debug, Clone, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Filling {
    pub ids: Vec<String>,
    pub cells: Vec<(String, String)>,
    pub unused: Vec<String>,
    /// Pictures that could not be fetched; their layers keep the address.
    pub missing: Vec<String>,
}

fn is_picture(v: &str) -> bool {
    assets::is_http_url(v) && v.split(['?', '#']).next().is_some_and(|p| [".png", ".jpg", ".jpeg", ".webp", ".gif", ".avif", ".svg"].iter().any(|e| p.to_ascii_lowercase().ends_with(e)))
}

/// Puts the pictures the image layers will show in the project, eight at a time, and points the
/// rows at them: a design never loads anything from the web.
fn pictures(dir: &Path, t: &mut Table, fields: &[String]) -> Vec<String> {
    let mut urls: Vec<String> = t.rows.iter().flat_map(|r| r.iter()).filter(|(k, v)| fields.contains(k) && assets::is_http_url(v)).map(|(_, v)| v.clone()).collect();
    urls.sort();
    urls.dedup();
    urls.truncate(MOST_ROWS);
    let (mut got, mut missing) = (BTreeMap::new(), vec![]);
    for some in urls.chunks(8) {
        let bytes: Vec<_> = std::thread::scope(|s| some.iter().map(|u| s.spawn(move || assets::fetch_bytes(u, MAX_BYTES))).collect::<Vec<_>>().into_iter().map(|h| h.join().unwrap_or_else(|_| Err("failed".into()))).collect());
        for (u, b) in some.iter().zip(bytes) {
            match b.and_then(|(b, ct)| assets::import_asset_bytes(dir, b, ct.as_deref(), u, None, None, None)) {
                Ok(v) => drop(got.insert(u.clone(), v["url"].as_str().unwrap_or_default().to_owned())),
                Err(_) => missing.push(u.clone()),
            }
        }
    }
    for v in t.rows.iter_mut().flat_map(|r| r.values_mut()) {
        if let Some(g) = got.get(v) {
            *v = g.clone();
        }
    }
    missing
}

/// Fills `id` with `t` (D-266). Blocking: pictures are fetched here, before the project is held.
#[allow(clippy::too_many_arguments)]
pub fn fill(ws: &Workspace, project: &str, page: &str, id: &str, map: &[(String, String)], mut t: Table, source: Option<&Source>, origin: &str) -> Result<Filling, String> {
    let dir = std::path::PathBuf::from(ws.with(project, |p| Ok(p.info().path))?);
    let shown: Vec<String> = t.fields.iter().filter(|f| t.rows.iter().any(|r| r.get(*f).is_some_and(|v| is_picture(v)))).cloned().collect();
    let missing = pictures(&dir, &mut t, &shown);
    let kept = source.map(|s| serde_json::to_string(s).unwrap_or_default());
    let f = ws.with(project, |p| p.fill(page, id, map, &t.fields, &t.rows, kept.as_deref(), origin))?;
    Ok(Filling { ids: f.ids, cells: f.cells, unused: f.unused, missing })
}

/// The source a layer's rows were filled from, if any.
pub fn source_of(ws: &Workspace, project: &str, page: &str, id: &str) -> Result<Option<Source>, String> {
    ws.with(project, |p| {
        let first = p.rows_of(page, id)?.into_iter().next().unwrap_or_default();
        Ok(p.page(page)?.node(&first).and_then(|n| beryl_core::components::link(&n, "rows").and_then(|s| serde_json::from_str(s).ok())))
    })
}

// ---------- commands ----------

/// The system file picker for a data file; None when cancelled.
#[tauri::command]
#[specta::specta]
pub async fn data_pick_file(app: AppHandle) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let picked = tauri::async_runtime::spawn_blocking(move || app.dialog().file().set_title("Fill with data").add_filter("Data", &["csv", "tsv", "txt", "xlsx", "json"]).blocking_pick_file()).await.map_err(|e| e.to_string())?;
    Ok(picked.and_then(|p| p.into_path().ok()).map(|p| p.display().to_string()))
}

#[tauri::command]
#[specta::specta]
pub async fn data_read(source: Source) -> Result<Table, String> {
    tauri::async_runtime::spawn_blocking(move || read(&source)).await.map_err(|e| e.to_string())?
}

#[tauri::command]
#[specta::specta]
pub async fn data_source(app: AppHandle, project: String, page: String, id: String) -> Result<Option<Source>, String> {
    let ws = app.state::<Arc<Workspace>>().inner().clone();
    tauri::async_runtime::spawn_blocking(move || source_of(&ws, &project, &page, &id)).await.map_err(|e| e.to_string())?
}

/// Fills a layer from a source; with no map, layers named like fields take them.
#[tauri::command]
#[specta::specta]
pub async fn data_fill(app: AppHandle, project: String, page: String, id: String, source: Source, map: Vec<(String, String)>) -> Result<Filling, String> {
    app.state::<Arc<crate::collab::CollabManager>>().ensure_can_edit_nodes(&project)?;
    let ws = app.state::<Arc<Workspace>>().inner().clone();
    tauri::async_runtime::spawn_blocking(move || fill(&ws, &project, &page, &id, &map, read(&source)?, Some(&source), LOCAL_USER)).await.map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn csv_with_quotes_breaks_and_other_separators() {
        let t = parse("\u{feff}Name,Price,Name\r\n\"Solo, basic\",\"$9 \"\"new\"\"\",x\r\n\r\n\"Two\nlines\",29,\r\n".as_bytes(), None).unwrap();
        assert_eq!(t.fields, ["Name", "Price", "Name 3"]);
        assert_eq!((t.rows[0]["Name"].as_str(), t.rows[0]["Price"].as_str(), t.rows[1]["Name"].as_str(), t.total), ("Solo, basic", "$9 \"new\"", "Two\nlines", 2));
        assert_eq!(parse(b"a;b\n1,5;2", None).unwrap().rows[0]["a"], "1,5");
        assert!(parse(b"<!doctype html>", None).unwrap_err().contains("web page"));
    }

    #[test]
    fn json_finds_its_list_and_flattens_it() {
        let j = br#"{"meta":{"n":2},"data":{"items":[{"id":1,"user":{"name":"Ana"},"tags":["a","b"]},{"id":2,"user":{"name":null},"ok":true}]}}"#;
        let t = parse(j, None).unwrap();
        assert_eq!(t.fields, ["id", "tags", "user.name", "ok"]);
        assert_eq!((t.rows[0]["user.name"].as_str(), t.rows[0]["tags"].as_str(), t.rows[1]["ok"].as_str()), ("Ana", "a, b", "true"));
        assert_eq!(parse(j, Some("data.items")).unwrap(), t);
        assert!(parse(j, Some("meta")).is_err());
    }

    #[test]
    fn excel_with_shared_words_gaps_and_dates() {
        let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (n, s) in [
            ("xl/workbook.xml", r#"<workbook><sheets><sheet name="Notes" sheetId="1" r:id="rId1"/><sheet name="Plans &amp; more" sheetId="2" r:id="rId2"/></sheets></workbook>"#),
            ("xl/_rels/workbook.xml.rels", r#"<Relationships><Relationship Id="rId1" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Target="/xl/worksheets/sheet2.xml"/></Relationships>"#),
            ("xl/sharedStrings.xml", r#"<sst><si><t>Name</t></si><si><r><t xml:space="preserve">Big </t></r><r><t>&lt;one&gt;</t></r></si></sst>"#),
            ("xl/styles.xml", r#"<styleSheet><cellStyleXfs><xf numFmtId="14"/></cellStyleXfs><cellXfs count="2"><xf numFmtId="0"/><xf numFmtId="14"/></cellXfs></styleSheet>"#),
            ("xl/worksheets/sheet1.xml", "<worksheet><sheetData/></worksheet>"),
            ("xl/worksheets/sheet2.xml", r#"<worksheet><sheetData><row r="1"><c r="A1" t="s"><v>0</v></c><c r="C1" t="inlineStr"><is><t>Since</t></is></c><c r="D1" t="str"><v>Sum</v></c></row><row r="2"><c r="A2" t="s"><v>1</v></c><c r="C2" s="1"><v>46016</v></c><c r="D2"><v>0.30000000000000004</v></c></row></sheetData></worksheet>"#),
        ] {
            z.start_file(n, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(s.as_bytes()).unwrap();
        }
        let b = z.finish().unwrap().into_inner();
        let t = parse(&b, Some("plans & more")).unwrap();
        assert_eq!(t.fields, ["Name", "column 2", "Since", "Sum"]);
        assert_eq!((t.rows[0]["Name"].as_str(), t.rows[0]["Since"].as_str(), t.rows[0]["Sum"].as_str()), ("Big <one>", "2025-12-25", "0.3"));
        assert!(parse(&b, Some("x")).unwrap_err().contains("Notes, Plans & more"));
    }

    #[test]
    fn a_sheets_link_reads_as_csv() {
        assert_eq!(direct("https://docs.google.com/spreadsheets/d/abc-1/edit#gid=7"), "https://docs.google.com/spreadsheets/d/abc-1/export?format=csv&gid=7");
    }
}
