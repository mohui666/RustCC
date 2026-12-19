//! XID identifiers and Unicode canonical normalization (UAX #15).
//! Tables contain just the relevant UCD properties. ASCII takes a fast path.
use super::*;
include!(concat!(env!("OUT_DIR"), "/unicode.rs"));

fn properties(c: u32) -> u32 {
    if c >= 1 << 20 {
        return 0;
    }
    let i = PROPS.partition_point(|&p| p >> 12 <= c);
    PROPS[i - 1] & 4095
}
pub(super) fn start(c: char) -> bool {
    if c.is_ascii() {
        c == '_' || c.is_ascii_alphabetic()
    } else {
        properties(c as u32) & 1 != 0
    }
}
fn combining(c: u32) -> u32 {
    properties(c) >> 4
}

fn decompose(c: u32, buf: &mut Vec<u32>) {
    if let Ok(i) = PAIRS.binary_search_by_key(&c, |p| p.0) {
        let (_, a, b) = PAIRS[i];
        decompose(a, buf);
        decompose(b, buf);
    } else {
        // Hangul syllables have no combining marks. Keeping them composed
        // is sufficient when testing NFC, including LV followed by T.
        buf.push(c);
    }
}
fn compose(a: u32, b: u32) -> Option<u32> {
    if (0x1100..0x1113).contains(&a) && (0x1161..0x1176).contains(&b) {
        return Some(0xac00 + ((a - 0x1100) * 21 + b - 0x1161) * 28);
    }
    if (0xac00..0xd7a4).contains(&a)
        && (a - 0xac00).is_multiple_of(28)
        && (0x11a8..0x11c3).contains(&b)
    {
        return Some(a + b - 0x11a7);
    }
    let i = COMPOSE
        .binary_search_by_key(&(a, b), |&k| {
            let (_, x, y) = PAIRS[usize::from(k)];
            (x, y)
        })
        .ok()?;
    Some(PAIRS[usize::from(COMPOSE[i])].0)
}
fn normalized(s: &str) -> bool {
    let mut prev = 0;
    let mut maybe = false;
    for c in s.chars() {
        let p = properties(c as u32);
        let class = p >> 4;
        if p & 4 != 0 || class != 0 && class < prev {
            return false;
        }
        maybe |= p & 8 != 0;
        prev = class;
    }
    if !maybe {
        return true;
    }
    let mut buf = Vec::with_capacity(s.len());
    for c in s.chars() {
        decompose(c as u32, &mut buf);
    }
    // Reorder each combining sequence stably, including hidden marks
    // from decompositions of precomposed starter characters.
    let mut first = 0;
    for i in 0..=buf.len() {
        if i == buf.len() || combining(buf[i]) == 0 {
            buf[first..i].sort_by_key(|&c| combining(c));
            first = i + 1;
        }
    }
    let mut out = 0;
    let mut starter = None;
    let mut blocked = 0;
    for i in 0..buf.len() {
        let c = buf[i];
        let class = combining(c);
        if (blocked == 0 || blocked < class)
            && let Some(j) = starter
            && let Some(pair) = compose(buf[j], c)
        {
            buf[j] = pair;
            continue;
        }
        if class == 0 {
            starter = Some(out);
        }
        blocked = class;
        buf[out] = c;
        out += 1;
    }
    s.chars().map(u32::from).eq(buf[..out].iter().copied())
}

pub(super) fn identifier(s: &str, at: usize) -> Result<(Spelling, usize)> {
    let mut n = 0;
    let mut value = String::new();
    let mut copied = 0;
    let bytes = s.as_bytes();
    while n < bytes.len() {
        let byte = bytes[n];
        if byte.is_ascii_alphanumeric() || byte == b'_' {
            n += 1;
        } else if byte == b'\\' && matches!(bytes.get(n + 1), Some(b'u' | b'U')) {
            let (ch, width) = escape::universal(&s[n..], at + n)?;
            if ch.is_ascii()
                || ch.is_control()
                || properties(ch as u32) & if n == 0 { 1 } else { 2 } == 0
            {
                return Err(error(at + n, "invalid identifier character"));
            }
            value.push_str(&s[copied..n]);
            value.push(ch);
            n += width;
            copied = n;
        } else if !byte.is_ascii() {
            let ch = s[n..].chars().next().unwrap();
            if properties(ch as u32) & if n == 0 { 1 } else { 2 } == 0 {
                return Err(error(at + n, "invalid identifier character"));
            }
            n += ch.len_utf8();
        } else {
            break;
        }
    }
    let value: Spelling = if copied == 0 {
        s[..n].into()
    } else {
        value.push_str(&s[copied..n]);
        Spelling::universal(&s[..n], value)
    };
    if !value.is_ascii() && !normalized(&value) {
        return Err(error(at, "identifier is not in NFC"));
    }
    Ok((value, n))
}

#[cfg(all(test, not(target_os = "none")))]
#[test]
fn nfc_vectors() {
    assert!(normalized("é각中"));
    assert!(!normalized("e\u{301}"));
    assert!(!normalized("\u{1100}\u{1161}"));
    assert!(!normalized("Å\u{323}"));
    let Some(path) = std::env::var_os("RUSTCC_NFC_CORPUS") else {
        return;
    };
    let mut count = 0;
    for row in std::fs::read_to_string(path).unwrap().lines() {
        if row.starts_with(['@', '#']) || row.is_empty() {
            continue;
        }
        let entries: Vec<String> = row
            .split(';')
            .take(5)
            .map(|seq| {
                seq.split_ascii_whitespace()
                    .map(|s| char::from_u32(u32::from_str_radix(s, 16).unwrap()).unwrap())
                    .collect()
            })
            .collect();
        assert_eq!(entries.len(), 5);
        for (i, t) in entries.iter().enumerate() {
            let expected = if i < 3 { &entries[1] } else { &entries[3] };
            assert_eq!(normalized(t), t == expected, "column {i}: {row}");
        }
        count += 1;
    }
    assert!(count > 20_000);
    std::println!("NFC vectors checked: {count}, five columns each");
}
