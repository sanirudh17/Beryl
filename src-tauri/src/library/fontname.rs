// SPDX-License-Identifier: AGPL-3.0-only
//! A font file's family, weight and style (D-200): read from the `name`, `OS/2` and `fvar`
//! tables of TTF, OTF and WOFF files, and from the file name for WOFF2 (whose tables are
//! Brotli-compressed) or when the tables say nothing.

use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Face {
    pub family: String,
    /// "400", or "100 900" for a variable font.
    pub weight: String,
    /// "normal" or "italic".
    pub style: String,
    /// "woff2", "woff", "ttf" or "otf".
    pub format: String,
    pub variable: bool,
}

fn u16_at(b: &[u8], o: usize) -> Option<u16> {
    Some(u16::from_be_bytes([*b.get(o)?, *b.get(o + 1)?]))
}
fn u32_at(b: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_be_bytes([*b.get(o)?, *b.get(o + 1)?, *b.get(o + 2)?, *b.get(o + 3)?]))
}

/// The font's tables by tag, decompressed (WOFF tables are zlib when smaller than their original).
fn tables(b: &[u8]) -> Option<Vec<([u8; 4], Vec<u8>)>> {
    let mut out = Vec::new();
    if b.starts_with(b"wOFF") {
        let n = u16_at(b, 12)? as usize;
        for i in 0..n.min(64) {
            let r = 44 + i * 20;
            let tag: [u8; 4] = b.get(r..r + 4)?.try_into().ok()?;
            let (off, comp, orig) = (u32_at(b, r + 4)? as usize, u32_at(b, r + 8)? as usize, u32_at(b, r + 12)? as usize);
            let data = b.get(off..off + comp)?;
            let data = if comp < orig { miniz_oxide::inflate::decompress_to_vec_zlib(data).ok()? } else { data.to_vec() };
            out.push((tag, data));
        }
        return Some(out);
    }
    let v = u32_at(b, 0)?;
    if v != 0x0001_0000 && &b[..4] != b"OTTO" && &b[..4] != b"true" {
        return None;
    }
    let n = u16_at(b, 4)? as usize;
    for i in 0..n.min(64) {
        let r = 12 + i * 16;
        let tag: [u8; 4] = b.get(r..r + 4)?.try_into().ok()?;
        let (off, len) = (u32_at(b, r + 8)? as usize, u32_at(b, r + 12)? as usize);
        out.push((tag, b.get(off..off + len)?.to_vec()));
    }
    Some(out)
}

fn name_string(t: &[u8], want: u16) -> Option<String> {
    let count = u16_at(t, 2)? as usize;
    let store = u16_at(t, 4)? as usize;
    let mut mac = None;
    for i in 0..count {
        let r = 6 + i * 12;
        let (platform, id, len, off) = (u16_at(t, r)?, u16_at(t, r + 6)?, u16_at(t, r + 8)? as usize, u16_at(t, r + 10)? as usize);
        if id != want {
            continue;
        }
        let raw = t.get(store + off..store + off + len)?;
        if platform == 3 || platform == 0 {
            let units: Vec<u16> = raw.as_chunks::<2>().0.iter().map(|c| u16::from_be_bytes(*c)).collect();
            let s = String::from_utf16_lossy(&units);
            if !s.trim().is_empty() {
                return Some(s.trim().to_owned());
            }
        } else if platform == 1 && mac.is_none() {
            mac = Some(raw.iter().map(|&c| c as char).collect::<String>().trim().to_owned());
        }
    }
    mac.filter(|s| !s.is_empty())
}

const WEIGHTS: &[(&str, u16)] = &[
    ("hairline", 100), ("thin", 100), ("extralight", 200), ("ultralight", 200), ("light", 300), ("book", 400), ("regular", 400), ("normal", 400),
    ("medium", 500), ("semibold", 600), ("demibold", 600), ("extrabold", 800), ("ultrabold", 800), ("bold", 700), ("black", 900), ("heavy", 900),
];

/// "PlusJakartaSans" → "Plus Jakarta Sans"; "inter" → "Inter".
fn words_of(s: &str) -> String {
    let mut out = String::new();
    let chars: Vec<char> = s.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        if c == '_' || c == ' ' {
            if !out.ends_with(' ') {
                out.push(' ');
            }
            continue;
        }
        let prev = i.checked_sub(1).map(|j| chars[j]);
        if c.is_uppercase() && prev.is_some_and(|p| p.is_lowercase()) {
            out.push(' ');
        }
        out.push(c);
    }
    let out = out.trim().to_owned();
    let mut cs = out.chars();
    match cs.next() {
        Some(f) => f.to_uppercase().collect::<String>() + cs.as_str(),
        None => out,
    }
}

/// What a file name says: "Inter-BoldItalic.woff2", "PlusJakartaSans[wght].ttf",
/// "inter-latin-700-italic.woff2", "Geist-Variable.woff2".
pub fn from_name(path: &str) -> Option<Face> {
    let file = path.rsplit('/').next()?;
    let (stem, ext) = file.rsplit_once('.')?;
    let format = ext.to_ascii_lowercase();
    if !matches!(format.as_str(), "woff2" | "woff" | "ttf" | "otf") {
        return None;
    }
    let lower = stem.to_ascii_lowercase();
    let variable = stem.contains('[') || lower.contains("variable") || lower.ends_with("-vf") || lower.ends_with("vf");
    let italic = lower.contains("italic") || lower.ends_with("-it") || lower.contains("oblique");
    let base = stem.split(['[', '-']).next().unwrap_or(stem);
    let family = words_of(base);
    let compact = lower.replace(['-', '_', ' '], "");
    let numeric = lower.split(['-', '_', ' ']).find_map(|p| p.parse::<u16>().ok().filter(|w| (100..=900).contains(w) && w % 100 == 0));
    let after = compact.strip_prefix(&base.to_ascii_lowercase().replace(['_', ' '], "")).unwrap_or(&compact).to_owned();
    let named = WEIGHTS.iter().find(|(w, _)| after.contains(w)).map(|(_, n)| *n);
    let weight = if variable { "100 900".to_owned() } else { numeric.or(named).unwrap_or(400).to_string() };
    Some(Face { family, weight, style: if italic { "italic" } else { "normal" }.into(), format, variable })
}

/// A face from the font's own tables where it can, else from its file name.
pub fn face(bytes: &[u8], path: &str) -> Option<Face> {
    let mut f = from_name(path)?;
    if let Some(ts) = tables(bytes) {
        let get = |tag: &[u8; 4]| ts.iter().find(|(t, _)| t == tag).map(|(_, d)| d.as_slice());
        if let Some(name) = get(b"name") {
            if let Some(fam) = name_string(name, 16).or_else(|| name_string(name, 1)) {
                f.family = fam;
            }
            let sub = name_string(name, 17).or_else(|| name_string(name, 2)).unwrap_or_default().to_ascii_lowercase();
            if sub.contains("italic") || sub.contains("oblique") {
                f.style = "italic".into();
            }
        }
        if let Some(os2) = get(b"OS/2") {
            if let Some(w) = u16_at(os2, 4).filter(|w| (1..=1000).contains(w)) {
                f.weight = w.to_string();
            }
            if u16_at(os2, 62).is_some_and(|sel| sel & 1 == 1) {
                f.style = "italic".into();
            }
        }
        if let Some(fvar) = get(b"fvar") {
            let (axes_off, count, size) = (u16_at(fvar, 4).unwrap_or(0) as usize, u16_at(fvar, 8).unwrap_or(0) as usize, u16_at(fvar, 10).unwrap_or(20) as usize);
            for i in 0..count.min(16) {
                let r = axes_off + i * size;
                if fvar.get(r..r + 4) == Some(b"wght".as_slice()) {
                    let fixed = |o: usize| u32_at(fvar, o).map(|v| (v >> 16) as u16);
                    if let (Some(lo), Some(hi)) = (fixed(r + 4), fixed(r + 12)) {
                        f.weight = format!("{lo} {hi}");
                        f.variable = true;
                    }
                }
            }
        }
    }
    Some(f)
}

/// A minimal TrueType file with `name` (family, subfamily) and `OS/2` (weight, italic bit), for tests.
#[cfg(test)]
pub(crate) fn test_ttf(family: &str, sub: &str, weight: u16, italic: bool) -> Vec<u8> {
    let utf16 = |s: &str| s.encode_utf16().flat_map(u16::to_be_bytes).collect::<Vec<u8>>();
    let (f, s) = (utf16(family), utf16(sub));
    let mut name = Vec::new();
    name.extend(0u16.to_be_bytes());
    name.extend(2u16.to_be_bytes());
    name.extend((6u16 + 24).to_be_bytes());
    for (id, len, off) in [(1u16, f.len() as u16, 0u16), (2, s.len() as u16, f.len() as u16)] {
        for v in [3u16, 1, 0x409, id, len, off] {
            name.extend(v.to_be_bytes());
        }
    }
    name.extend(&f);
    name.extend(&s);
    let mut os2 = vec![0u8; 78];
    os2[4..6].copy_from_slice(&weight.to_be_bytes());
    os2[62..64].copy_from_slice(&(if italic { 1u16 } else { 0x40 }).to_be_bytes());
    let mut out = Vec::new();
    out.extend(0x0001_0000u32.to_be_bytes());
    out.extend(2u16.to_be_bytes());
    out.extend([0u8; 6]);
    let off1 = 12 + 32;
    let off2 = off1 + name.len();
    for (tag, off, len) in [(b"OS/2", off2, os2.len()), (b"name", off1, name.len())] {
        out.extend(tag);
        out.extend(0u32.to_be_bytes());
        out.extend((off as u32).to_be_bytes());
        out.extend((len as u32).to_be_bytes());
    }
    out.extend(&name);
    out.extend(&os2);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_say_family_weight_and_style() {
        let f = from_name("fonts/webfonts/Inter-BoldItalic.woff2").unwrap();
        assert_eq!((f.family.as_str(), f.weight.as_str(), f.style.as_str(), f.format.as_str()), ("Inter", "700", "italic", "woff2"));
        let f = from_name("PlusJakartaSans[wght].ttf").unwrap();
        assert_eq!((f.family.as_str(), f.weight.as_str(), f.variable), ("Plus Jakarta Sans", "100 900", true));
        let f = from_name("files/inter-latin-600-normal.woff2").unwrap();
        assert_eq!((f.family.as_str(), f.weight.as_str(), f.style.as_str()), ("Inter", "600", "normal"));
        let f = from_name("Manrope-ExtraBold.otf").unwrap();
        assert_eq!(f.weight, "800");
        assert!(from_name("README.md").is_none());
    }

    #[test]
    fn tables_win_over_the_file_name() {
        let ttf = test_ttf("Hedvig Letters", "Italic", 300, true);
        let f = face(&ttf, "fonts/hl.ttf").unwrap();
        assert_eq!((f.family.as_str(), f.weight.as_str(), f.style.as_str()), ("Hedvig Letters", "300", "italic"));
    }
}
