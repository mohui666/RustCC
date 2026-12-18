//! Decode each literal in its destination encoding. Numeric escapes
//! specify one code unit and need not be valid Unicode scalar values.
use super::*;

pub(super) fn universal(s: &str, at: usize) -> Result<(char, usize)> {
    let n = if s.starts_with("\\u") { 6 } else { 10 };
    let digits = s
        .get(2..n)
        .filter(|d| d.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or_else(|| error(at, "invalid universal character name"))?;
    let ch = char::from_u32(u32::from_str_radix(digits, 16).unwrap())
        .ok_or_else(|| error(at, "invalid Unicode scalar"))?;
    Ok((ch, n))
}

fn scalar(ch: char, width: usize, out: &mut Vec<u8>) {
    match width {
        1 => out.extend_from_slice(ch.encode_utf8(&mut [0; 4]).as_bytes()),
        2 => {
            for c in ch.encode_utf16(&mut [0; 2]) {
                out.extend_from_slice(&c.to_le_bytes());
            }
        }
        _ => out.extend_from_slice(&(ch as u32).to_le_bytes()),
    }
}

pub(crate) fn append_literal(
    token: &str,
    at: usize,
    width: usize,
    out: &mut Vec<u8>,
) -> Result<()> {
    let start = token
        .find(['\'', '"'])
        .ok_or_else(|| error(at, "invalid literal"))?
        + 1;
    let mut s = token
        .get(start..token.len() - 1)
        .ok_or_else(|| error(at, "invalid literal"))?;
    while !s.is_empty() {
        let Some(tail) = s.strip_prefix('\\') else {
            let n = s.find('\\').unwrap_or(s.len());
            if width == 1 {
                out.extend_from_slice(&s.as_bytes()[..n]);
            } else {
                for c in s[..n].chars() {
                    scalar(c, width, out);
                }
            }
            s = &s[n..];
            continue;
        };
        let x = *tail
            .as_bytes()
            .first()
            .ok_or_else(|| error(at, "missing escape"))?;
        if matches!(x, b'u' | b'U') {
            let (ch, n) = universal(s, at)?;
            scalar(ch, width, out);
            s = &s[n..];
            continue;
        }
        if !x.is_ascii() {
            return Err(error(at, "unknown escape"));
        }
        s = &tail[1..];
        let unit = match x {
            b'n' => 10,
            b't' => 9,
            b'r' => 13,
            b'a' => 7,
            b'b' => 8,
            b'f' => 12,
            b'v' => 11,
            b'\\' | b'?' | b'\'' | b'"' => u32::from(x),
            b'x' | b'0'..=b'7' => {
                let hex = x == b'x';
                let base = if hex { 16 } else { 8 };
                let mut n = if hex { 0 } else { u32::from(x - b'0') };
                let mut count = 0;
                while let Some(d) = s
                    .as_bytes()
                    .first()
                    .and_then(|b| char::from(*b).to_digit(base))
                {
                    n = n
                        .checked_mul(base)
                        .and_then(|v| v.checked_add(d))
                        .ok_or_else(|| error(at, "invalid numeric escape"))?;
                    s = &s[1..];
                    count += 1;
                    if !hex && count == 2 {
                        break;
                    }
                }
                if hex && count == 0 || width < 4 && n >= 1 << (width * 8) {
                    return Err(error(at, "invalid numeric escape"));
                }
                n
            }
            _ => return Err(error(at, "unknown escape")),
        };
        out.extend_from_slice(&unit.to_le_bytes()[..width]);
    }
    Ok(())
}

pub(crate) fn character(s: &str, at: usize) -> Result<i64> {
    let (prefix, _) = s
        .split_once('\'')
        .ok_or_else(|| error(at, "invalid character"))?;
    let width = match prefix {
        "" | "u8" => 1,
        "u" => 2,
        _ => 4,
    };
    let mut units = Vec::new();
    append_literal(s, at, width, &mut units)?;
    if units.is_empty() {
        return Err(error(at, "empty character"));
    }
    if prefix.is_empty() {
        if units.len() == 1 {
            return Ok(i64::from(units[0] as i8));
        }
        // Multicharacter integer constants pack the last four bytes, most
        // significant byte first, and have the signed int result type.
        return Ok(i64::from(
            units.iter().fold(0i32, |n, &c| (n << 8) | i32::from(c)),
        ));
    }
    if units.len() != width {
        return Err(error(at, "expected one code unit"));
    }
    let mut bytes = [0; 4];
    bytes[..width].copy_from_slice(&units);
    Ok(if prefix == "L" {
        i64::from(i32::from_le_bytes(bytes))
    } else {
        i64::from(u32::from_le_bytes(bytes))
    })
}
