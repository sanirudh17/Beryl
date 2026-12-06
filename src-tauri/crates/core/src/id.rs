// SPDX-License-Identifier: AGPL-3.0-only
//! Stable eight-character node ids (`data-b-id`). The first character is a letter, so an id is
//! also a valid CSS identifier and `#id`-free selector value.

const ALPHA: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";
const ALNUM: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";

pub const ID_LEN: usize = 8;

/// Fills `out` with uniform picks from `set` (rejection sampling, so no modulo bias).
fn pick(set: &[u8], out: &mut Vec<u8>, n: usize) {
    let limit = 256 - (256 % set.len());
    let mut buf = [0u8; 32];
    while out.len() < n {
        getrandom::fill(&mut buf).expect("the OS random source is available");
        for &b in &buf {
            if (b as usize) < limit && out.len() < n {
                out.push(set[b as usize % set.len()]);
            }
        }
    }
}

/// A fresh random id. Collisions are checked by the caller against the document.
pub fn new_id() -> String {
    let mut out = Vec::with_capacity(ID_LEN);
    pick(ALPHA, &mut out, 1);
    pick(ALNUM, &mut out, ID_LEN);
    String::from_utf8(out).expect("ascii")
}

/// Whether `s` has the shape of a Beryl id.
pub fn is_id(s: &str) -> bool {
    s.len() == ID_LEN
        && s.as_bytes()[0].is_ascii_alphabetic()
        && s.bytes().all(|b| b.is_ascii_alphanumeric())
}

/// A random lowercase token of `n` characters, for ids that are not node ids (pages, turns).
pub fn token(n: usize) -> String {
    let mut out = Vec::with_capacity(n);
    pick(&ALNUM[..36], &mut out, n);
    String::from_utf8(out).expect("ascii")
}

/// Random digits for order jitter.
pub(crate) fn random_bytes(n: usize) -> Vec<u8> {
    let mut v = vec![0u8; n];
    getrandom::fill(&mut v).expect("the OS random source is available");
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_have_the_right_shape() {
        for _ in 0..1000 {
            let id = new_id();
            assert!(is_id(&id), "{id}");
        }
        assert!(!is_id("1abcdefg"));
        assert!(!is_id("abc"));
        assert!(!is_id("abcdefg!"));
    }

    #[test]
    fn ids_do_not_repeat() {
        let set: std::collections::HashSet<_> = (0..10_000).map(|_| new_id()).collect();
        assert_eq!(set.len(), 10_000);
    }
}
