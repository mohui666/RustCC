//! The standard library is C source compiled by this compiler. Include only
//! functions reachable from identifiers in the current translation units.
use super::pp::{Word, tokens};
use crate::Result;
pub fn runtime_tokens(source: &str) -> Result<Vec<Word>> {
    tokens(source, 0)
}
use alloc::{string::String, vec::Vec};

pub fn header(name: &str) -> Option<&'static str> {
    macro_rules! h {
        ($file:literal) => {
            include_str!(concat!("../libc/include/", $file))
        };
    }
    Some(match name {
        "wchar.h" => h!("wchar.h"),
        "uchar.h" => h!("uchar.h"),
        "wctype.h" => h!("wctype.h"),
        "stdbit.h" => h!("stdbit.h"),
        "stdckdint.h" => h!("stdckdint.h"),
        "stdint.h" => h!("stdint.h"),
        "inttypes.h" => h!("inttypes.h"),
        "stdbool.h" => h!("stdbool.h"),
        "iso646.h" => h!("iso646.h"),
        "stdalign.h" => h!("stdalign.h"),
        "stdnoreturn.h" => h!("stdnoreturn.h"),
        "assert.h" => h!("assert.h"),
        "ctype.h" => h!("ctype.h"),
        "complex.h" => h!("complex.h"),
        "errno.h" => h!("errno.h"),
        "float.h" => h!("float.h"),
        "limits.h" => h!("limits.h"),
        "locale.h" => h!("locale.h"),
        "fenv.h" => h!("fenv.h"),
        "tgmath.h" => include_str!(concat!(env!("OUT_DIR"), "/tgmath.h")),
        "math.h" => h!("math.h"),
        "setjmp.h" => h!("setjmp.h"),
        "signal.h" => h!("signal.h"),
        "stdatomic.h" => h!("stdatomic.h"),
        "stdarg.h" => h!("stdarg.h"),
        "stddef.h" => h!("stddef.h"),
        "stdio.h" => h!("stdio.h"),
        "stdlib.h" => h!("stdlib.h"),
        "string.h" => h!("string.h"),
        "time.h" => h!("time.h"),
        "threads.h" => h!("threads.h"),
        _ => return None,
    })
}

struct RuntimeFunction {
    name: &'static str,
    decl: &'static str,
    body: &'static str,
    deps: &'static [usize],
}
include!(concat!(env!("OUT_DIR"), "/runtime.rs"));
// Only specialize when every reference is a direct call with an ordinary
// string token. Indirection, concatenation, numeric escapes, field sizes,
// precision, and object-file imports all retain the complete implementation.
fn plain_printf(tokens: &[Word]) -> bool {
    let [open, fmt, after, ..] = tokens else {
        return false;
    };
    if open.s != "(" || !matches!(after.s.as_str(), "," | ")") {
        return false;
    }
    let Some(text) = fmt.s.strip_prefix('"').and_then(|s| s.strip_suffix('"')) else {
        return false;
    };
    let mut chars = text.bytes().peekable();
    while let Some(b) = chars.next() {
        match b {
            b'\\' => {
                if !matches!(chars.next(), Some(b'n' | b't' | b'r' | b'\\' | b'"')) {
                    return false;
                }
            }
            b'%' => {
                let wide = chars.next_if_eq(&b'l').is_some();
                if wide {
                    chars.next_if_eq(&b'l');
                }
                match chars.next() {
                    Some(b'i' | b'd' | b'u' | b'b' | b'B' | b'x' | b'X' | b'o') => {}
                    Some(b'%' | b's' | b'c') if !wide => {}
                    _ => return false,
                }
            }
            _ => {}
        }
    }
    true
}

// Match one literal real conversion. Delimiters inside either preceding
// argument do not separate arguments (e.g. a call computing the size).
fn real_snprintf(tokens: &[Word], decimal: &mut bool) -> bool {
    if !tokens.first().is_some_and(|t| t.s == "(") {
        return false;
    }
    let mut depth = 0usize;
    let mut commas = 0;
    for (i, t) in tokens.iter().enumerate().skip(1) {
        match t.s.as_str() {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" if depth == 0 => return false,
            ")" | "]" | "}" => depth -= 1,
            "," if depth == 0 => {
                commas += 1;
                if commas != 2 {
                    continue;
                }
                let [fmt, next, ..] = &tokens[i + 1..] else {
                    return false;
                };
                if next.s != "," {
                    return false;
                }
                let Some(spec) = fmt.s.strip_prefix("\"%").and_then(|s| s.strip_suffix('"')) else {
                    return false;
                };
                let Some(digits) = spec.strip_suffix(['e', 'E', 'g', 'G', 'f', 'F', 'a', 'A'])
                else {
                    return false;
                };
                *decimal &= !spec.ends_with(['a', 'A']);
                return digits.is_empty()
                    || digits.strip_prefix('.').is_some_and(|s| {
                        s.is_empty()
                            || s.bytes().all(|c| c.is_ascii_digit())
                                && s.parse::<u32>().is_ok_and(|n| n <= 1100)
                    });
            }
            _ => {}
        }
    }
    false
}

pub fn select(units: &[Vec<Word>]) -> Result<(Vec<Word>, Vec<&'static str>)> {
    let mut selected = [false; FUNCTIONS.len()];
    let mut work = Vec::new();
    let mut request = |name: &str| {
        if let Ok(id) = FUNCTIONS.binary_search_by_key(&name, |f| f.name)
            && !selected[id]
        {
            work.push(id);
            selected[id] = true;
        }
    };
    let (mut complex, mut product, mut quotient) = (false, false, false);
    let mut threads = false;
    let mut plain = true;
    let mut real = true;
    let mut decimal = true;
    for unit in units {
        for (i, w) in unit.iter().enumerate() {
            match w.s.as_str() {
                "_Complex" | "__rcc_cmplxf" | "__rcc_cmplx" | "__rcc_cmplxl" | "\"complex\"" => {
                    complex = true
                }
                "*" | "*=" => product = true,
                "/" | "/=" => quotient = true,
                _ => {}
            }
            if w.s == "\"threads\"" {
                threads = true;
            }
            if super::pp::ident(&w.s) {
                match w.s.as_str() {
                    "printf" => {
                        plain &= plain_printf(&unit[i + 1..]);
                        request("printf");
                    }
                    "snprintf" => {
                        real &= real_snprintf(&unit[i + 1..], &mut decimal);
                        request("snprintf");
                    }
                    "__rcc_bitop" => request("__rcc_bits"),
                    "thread_local" | "_Thread_local" | "thrd_create" => {
                        request("__rcc_tls_register");
                        request(&w.s);
                    }
                    "atexit" => {
                        request("atexit");
                        request("__rcc_finish");
                    }
                    name => request(name),
                }
            }
        }
    }
    if complex {
        if product {
            request("__rcc_cprod");
        }
        if quotient {
            request("__rcc_cquot");
        }
    }
    let mut declarations = String::new();
    let mut bodies = Vec::new();
    while let Some(id) = work.pop() {
        let f = &FUNCTIONS[id];
        threads |= f.name == "call_once"
            || f.name == "__rcc_tls_register"
            || ["thrd_", "mtx_", "cnd_", "tss_"]
                .iter()
                .any(|p| f.name.starts_with(p));
        declarations.push_str(f.decl);
        declarations.push_str(";\n");
        let (body, deps) =
            if plain && f.name == "printf" && !PRINTF_USERS.iter().any(|&i| selected[i]) {
                FAST_PRINTF
            } else if real && f.name == "snprintf" && !SNPRINTF_USERS.iter().any(|&i| selected[i]) {
                if decimal {
                    DECIMAL_SNPRINTF
                } else {
                    FAST_SNPRINTF
                }
            } else {
                (f.body, f.deps)
            };
        bodies.push(body);
        for &next in deps {
            if !selected[next] {
                selected[next] = true;
                work.push(next);
            }
        }
    }
    let mut prefix = tokens(GLOBALS, 0)?;
    if threads {
        prefix.extend(tokens(THREAD_GLOBALS, 0)?);
    }
    prefix.extend(tokens("struct timespec {time_t tv_sec;long tv_nsec;};", 0)?);
    prefix.extend(tokens(&declarations, 0)?);
    for t in &mut prefix {
        t.at = 0;
    }
    Ok((prefix, bodies))
}
