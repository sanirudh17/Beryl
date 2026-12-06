// SPDX-License-Identifier: AGPL-3.0-only
//! Fractional indices for sibling order (ARCHITECTURE §2.2). Keys are base-62 digit strings
//! compared byte-wise, never ending in the zero digit. A key between two others always exists,
//! and a two-digit random suffix keeps concurrent inserts at the same spot from tying (siblings
//! are sorted by `(order, id)` in any case).

const DIGITS: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
const BASE: usize = 62;

fn digit(b: u8) -> usize {
    DIGITS.iter().position(|&d| d == b).expect("order keys hold base-62 digits only")
}

/// Whether `s` is a well-formed key.
pub fn is_key(s: &str) -> bool {
    !s.is_empty() && !s.ends_with('0') && s.bytes().all(|b| DIGITS.contains(&b))
}

/// The midpoint of `a` and `b` (`b = None` is +infinity). Requires `a < b`, both without
/// trailing zero digits; `a` may be empty (−infinity).
fn midpoint(a: &[u8], b: Option<&[u8]>) -> Vec<u8> {
    if let Some(b) = b {
        // Skip the common prefix, padding `a` with zeros.
        let mut n = 0;
        while n < b.len() && a.get(n).copied().unwrap_or(b'0') == b[n] {
            n += 1;
        }
        if n > 0 {
            let mut out = b[..n].to_vec();
            let rest_a = if n < a.len() { &a[n..] } else { &[][..] };
            out.extend(midpoint(rest_a, Some(&b[n..])));
            return out;
        }
    }
    let da = a.first().map_or(0, |&c| digit(c));
    let db = b.map_or(BASE, |b| digit(b[0]));
    if db - da > 1 {
        vec![DIGITS[(da + db) / 2]]
    } else if let Some(b) = b.filter(|b| b.len() > 1) {
        vec![b[0]]
    } else {
        let mut out = vec![DIGITS[da]];
        let rest_a = if a.len() > 1 { &a[1..] } else { &[][..] };
        out.extend(midpoint(rest_a, None));
        out
    }
}

/// A key strictly between `a` and `b` (either may be absent), without jitter.
pub fn between(a: Option<&str>, b: Option<&str>) -> String {
    let a = a.unwrap_or("");
    if let Some(b) = b {
        assert!(a < b, "order keys out of order: {a:?} >= {b:?}");
    }
    String::from_utf8(midpoint(a.as_bytes(), b.map(str::as_bytes))).expect("ascii")
}

/// A key strictly between `a` and `b` with a random two-digit suffix.
pub fn between_jittered(a: Option<&str>, b: Option<&str>) -> String {
    let base = between(a, b);
    let r = crate::id::random_bytes(2);
    let mut k = base.clone();
    k.push(DIGITS[1 + r[0] as usize % (BASE - 1)] as char);
    k.push(DIGITS[1 + r[1] as usize % (BASE - 1)] as char);
    let above = a.is_none_or(|a| k.as_str() > a);
    let below = b.is_none_or(|b| k.as_str() < b);
    if above && below { k } else { base }
}

/// `n` increasing keys strictly between `a` and `b`, spread evenly enough for later inserts.
pub fn n_between(a: Option<&str>, b: Option<&str>, n: usize) -> Vec<String> {
    let mut out = Vec::with_capacity(n);
    let mut prev = a.map(str::to_owned);
    for _ in 0..n {
        let k = between(prev.as_deref(), b);
        prev = Some(k.clone());
        out.push(k);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn basics() {
        assert_eq!(between(None, None), "V");
        let a = between(None, Some("V"));
        assert!(a.as_str() < "V");
        let b = between(Some("V"), None);
        assert!(b.as_str() > "V");
        let c = between(Some("V"), Some("W"));
        assert!("V" < c.as_str() && c.as_str() < "W", "{c}");
        let d = between(Some("1"), Some("11"));
        assert!("1" < d.as_str() && d.as_str() < "11", "{d}");
        assert!(is_key(&d));
    }

    #[test]
    fn appending_many_stays_ordered() {
        let mut keys = vec![between(None, None)];
        for _ in 0..500 {
            let last = keys.last().cloned();
            keys.push(between_jittered(last.as_deref(), None));
        }
        for w in keys.windows(2) {
            assert!(w[0] < w[1]);
        }
        let mut front = vec![between(None, None)];
        for _ in 0..500 {
            let first = front.first().cloned();
            front.insert(0, between_jittered(None, first.as_deref()));
        }
        for w in front.windows(2) {
            assert!(w[0] < w[1], "{} {}", w[0], w[1]);
        }
    }

    proptest! {
        #[test]
        fn random_inserts_stay_ordered(picks in proptest::collection::vec(0usize..1000, 1..200)) {
            let mut keys: Vec<String> = Vec::new();
            for p in picks {
                let i = if keys.is_empty() { 0 } else { p % (keys.len() + 1) };
                let a = if i == 0 { None } else { Some(keys[i - 1].clone()) };
                let b = keys.get(i).cloned();
                let k = between_jittered(a.as_deref(), b.as_deref());
                prop_assert!(is_key(&k));
                keys.insert(i, k);
            }
            for w in keys.windows(2) {
                prop_assert!(w[0] < w[1]);
            }
        }
    }
}
