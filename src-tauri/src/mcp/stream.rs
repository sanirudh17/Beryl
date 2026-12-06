// SPDX-License-Identifier: AGPL-3.0-only
//! `stream_html`: a section arrives in chunks and lands element by element (Doop's healing).
//! Each chunk is appended to a buffer; every complete top-level element in it is inserted at
//! once, and the unfinished tail waits for the next chunk. `done` inserts whatever is left (the
//! engine's parser closes open tags).

/// One stream in flight: where it goes and what has not landed yet.
#[derive(Debug, Default, Clone)]
pub struct Stream {
    pub parent: String,
    pub buf: String,
    pub created: Vec<String>,
}

const VOID: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track", "wbr",
];
/// Elements whose content is raw text up to their end tag.
const RAW: &[&str] = &["script", "style", "textarea", "title"];

/// The length of the longest prefix of `s` that ends right after a complete top-level element
/// (or top-level text followed by a tag). Zero if nothing is complete yet.
pub fn complete_prefix(s: &str) -> usize {
    let b = s.as_bytes();
    let mut depth = 0usize;
    let mut i = 0usize;
    let mut last = 0usize;
    while i < b.len() {
        if b[i] != b'<' {
            i += 1;
            continue;
        }
        // Top-level text before this tag is complete.
        if depth == 0 && i > last && !s[last..i].trim().is_empty() {
            last = i;
        }
        if s[i..].starts_with("<!--") {
            match s[i..].find("-->") {
                Some(e) => {
                    i += e + 3;
                    if depth == 0 {
                        last = i;
                    }
                    continue;
                }
                None => return last,
            }
        }
        let Some(end) = tag_end(b, i) else { return last };
        let inner = &s[i + 1..end];
        let closing = inner.starts_with('/');
        let name: String = inner
            .trim_start_matches('/')
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '-')
            .collect::<String>()
            .to_ascii_lowercase();
        i = end + 1;
        if name.is_empty() {
            continue;
        }
        if closing {
            depth = depth.saturating_sub(1);
        } else if inner.ends_with('/') || VOID.contains(&name.as_str()) {
            // Self-contained.
        } else if RAW.contains(&name.as_str()) {
            let close = format!("</{name}");
            match s[i..].to_ascii_lowercase().find(&close) {
                Some(e) => match tag_end(b, i + e) {
                    Some(e2) => i = e2 + 1,
                    None => return last,
                },
                None => return last,
            }
        } else {
            depth += 1;
        }
        if depth == 0 {
            last = i;
        }
    }
    last
}

/// The index of the `>` that ends the tag starting at `start`, skipping quoted attribute values.
fn tag_end(b: &[u8], start: usize) -> Option<usize> {
    let mut quote = 0u8;
    for (k, &c) in b.iter().enumerate().skip(start + 1) {
        if quote != 0 {
            if c == quote {
                quote = 0;
            }
        } else if c == b'"' || c == b'\'' {
            quote = c;
        } else if c == b'>' {
            return Some(k);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::complete_prefix;

    #[test]
    fn waits_for_whole_elements() {
        assert_eq!(complete_prefix("<div><p>Hi</p>"), 0);
        let s = "<div><p>Hi</p></div><section><h2>T";
        assert_eq!(&s[..complete_prefix(s)], "<div><p>Hi</p></div>");
        let s = "<img src=\"a>b.png\"><br><p>x";
        assert_eq!(&s[..complete_prefix(s)], "<img src=\"a>b.png\"><br>");
        let s = "<style>p > a { color: red }</style><p>";
        assert_eq!(&s[..complete_prefix(s)], "<style>p > a { color: red }</style>");
        let s = "<!-- note --><div title='x'></div><di";
        assert_eq!(&s[..complete_prefix(s)], "<!-- note --><div title='x'></div>");
        assert_eq!(complete_prefix("<div class=\"a"), 0);
    }
}
