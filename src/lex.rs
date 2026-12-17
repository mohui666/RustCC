use crate::{Result, error};
use alloc::{collections::BTreeMap, vec::Vec};

#[derive(Clone, Copy, Debug)]
pub struct Token<'s> {
    pub text: &'s str,
    pub at: usize,
}
pub fn ident(s: &str) -> bool {
    s.as_bytes()
        .first()
        .is_some_and(|b| b.is_ascii_alphabetic() || *b == b'_')
}
pub fn integer(tok: Token<'_>) -> Result<i32> {
    let s = tok.text;
    let (digits, base) = if s.starts_with("0x") || s.starts_with("0X") {
        (&s[2..], 16)
    } else if s.starts_with('0') {
        (s, 8)
    } else {
        (s, 10)
    };
    i32::from_str_radix(digits, base)
        .map_err(|_| error(tok.at, "expected a signed 32-bit integer constant"))
}
pub fn scan(src: &str) -> Result<Vec<Token<'_>>> {
    let mut tokens = Vec::new();
    let mut defs = BTreeMap::new();
    let mut i = 0;
    let b = src.as_bytes();
    let mut line_start = true;
    while i < b.len() {
        let start = i;
        let rest = &src[i..];
        let c = b[i];
        if c.is_ascii_whitespace() {
            line_start |= c == b'\n';
            i += 1;
            continue;
        }
        if let Some(tail) = rest.strip_prefix("/*") {
            i += tail
                .find("*/")
                .ok_or_else(|| error(start, "unterminated comment"))?
                + 4;
            line_start |= src[start..i].contains('\n');
            continue;
        }
        if c == b'#' && line_start {
            let line = rest.lines().next().unwrap_or("");
            let directive = line[1..].trim();
            if directive
                .strip_prefix("include")
                .is_some_and(|s| s.trim() == "<stdio.h>")
            {
                // Declarations for the three builtins live in the compiler.
            } else {
                let mut parts = directive.split_whitespace();
                match (parts.next(), parts.next(), parts.next(), parts.next()) {
                    (Some("define"), Some(name), Some(val), None)
                        if ident(name)
                            && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') =>
                    {
                        integer(Token {
                            text: val,
                            at: start,
                        })?;
                        if !val.as_bytes()[0].is_ascii_digit() {
                            return Err(error(start, "macro requires a non-negative integer"));
                        }
                        defs.insert(name, val);
                    }
                    (Some("undef"), Some(name), None, None) => {
                        defs.remove(name);
                    }
                    _ => return Err(error(start, "unsupported preprocessor directive")),
                }
            }
            i += line.len();
            continue;
        }
        line_start = false;
        if ident(rest) || c.is_ascii_digit() {
            i += 1;
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                i += 1;
            }
        } else if c == b'"' || c == b'\'' {
            i += 1;
            loop {
                if i >= b.len() || b[i] == b'\n' {
                    return Err(error(start, "unterminated literal"));
                }
                if b[i] == c {
                    i += 1;
                    break;
                }
                if b[i] == b'\\' {
                    i += 1;
                }
                i += 1;
            }
        } else if let Some(p) = [
            "<<=", ">>=", "==", "!=", "<=", ">=", "++", "--", "+=", "-=", "*=", "/=", "%=", "&=",
            "^=", "|=", "&&", "||", "<<", ">>",
        ]
        .iter()
        .find(|p| rest.starts_with(**p))
        {
            i += p.len();
        } else if b"[](){};,+-*/%=<>!~&|^?:".contains(&c) {
            i += 1;
        } else {
            return Err(error(i, "unexpected character"));
        }
        let raw = &src[start..i];
        tokens.push(Token {
            text: defs.get(raw).copied().unwrap_or(raw),
            at: start,
        });
    }
    tokens.push(Token { text: "", at: i });
    Ok(tokens)
}

pub fn decode(tok: Token<'_>) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut bytes = tok.text[1..tok.text.len() - 1].bytes();
    while let Some(c) = bytes.next() {
        if c != b'\\' {
            out.push(c);
            continue;
        }
        out.push(match bytes.next() {
            Some(b'n') => 10,
            Some(b't') => 9,
            Some(b'r') => 13,
            Some(b'0') => 0,
            Some(c @ (b'\'' | b'"' | b'\\' | b'?')) => c,
            _ => return Err(error(tok.at, "unsupported escape sequence")),
        });
    }
    Ok(out)
}
