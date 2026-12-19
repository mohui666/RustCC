//! The standard library is C source compiled by this compiler. Include only
//! functions reachable from identifiers in the current translation units.
mod printf;
use super::pp::{Word, tokens};
use crate::Result;
use alloc::{borrow::Cow, string::String, vec::Vec};

pub(super) struct Definition {
    pub name: &'static str,
    body: Body,
}

// Keep the body compressed until its declaration has been processed.
// The decoded source can be discarded as soon as it has been tokenized.
enum Body {
    Runtime(u32, u32),
    Variant(Cow<'static, str>),
}

impl Definition {
    pub fn tokens(self) -> Result<Vec<Word>> {
        let body = match self.body {
            Body::Runtime(start, end) => source(start, end),
            Body::Variant(text) => text,
        };
        tokens(&body, 0)
    }
}

#[cfg(not(target_os = "none"))]
fn source(start: u32, end: u32) -> Cow<'static, str> {
    let text = include_str!(concat!(env!("OUT_DIR"), "/library.bin"));
    Cow::Borrowed(&text[start as usize..end as usize])
}

#[cfg(target_os = "none")]
include!(concat!(env!("OUT_DIR"), "/dictionary.rs"));

#[cfg(target_os = "none")]
fn source(start: u32, end: u32) -> Cow<'static, str> {
    let data = include_bytes!(concat!(env!("OUT_DIR"), "/library.bin"));
    let bytes = &data[start as usize..end as usize];
    let n = bytes.iter().map(|&x| DICTIONARY[x as usize].len()).sum();
    let mut text = Vec::with_capacity(n);
    for &b in bytes {
        text.extend_from_slice(DICTIONARY[b as usize]);
    }
    Cow::Owned(String::from_utf8(text).unwrap())
}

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
    decl: u32,
    body: u32,
    end: u32,
    deps: &'static [usize],
}
include!(concat!(env!("OUT_DIR"), "/runtime.rs"));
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

pub fn select(units: &[Vec<Word>]) -> Result<(Vec<Word>, Vec<Definition>)> {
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
    let mut scanner = false;
    let mut wide = false;
    let mut console = true;
    let mut plain = true;
    let mut identical = true;
    let mut format = None;
    let mut real = true;
    let mut decimal = true;
    for unit in units {
        for (i, w) in unit.iter().enumerate() {
            match w.s.as_str() {
                "_Complex" | "__rcc_cmplxf" | "__rcc_cmplx" | "__rcc_cmplxl" | "\"complex\"" => {
                    complex = true
                }
                "__out" | "__in" | "__err" | "__read" | "__write" | "__close" => console = false,
                "_BitInt" => {
                    wide |= !matches!(unit.get(i+1..i+4),Some([left,n,right]) if left.s=="(" && right.s==")" && super::pp::number(&n.s).is_some_and(|v|v<=64));
                }
                lit if lit.as_bytes().first().is_some_and(u8::is_ascii_digit)
                    && ["wb", "WB"]
                        .iter()
                        .any(|s| lit.trim_end_matches(['u', 'U']).ends_with(s)) =>
                {
                    let end = lit.trim_end_matches(['u', 'U']);
                    let digits = end[..end.len() - 2].trim_end_matches(['u', 'U']);
                    wide |= super::pp::number(digits)
                        .is_none_or(|v| v > i64::MAX as u64 && lit.len() == digits.len() + 2);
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
                        if let Some(text) = printf::plain(&unit[i + 1..]) {
                            identical &= format.is_none_or(|old| old == text);
                            format = Some(text);
                        } else {
                            plain = false;
                        }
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
    if wide {
        for name in [
            "__rcc_wide_cast",
            "__rcc_wide_cmp",
            "__rcc_wide_truth",
            "__rcc_wide_eval",
            "__rcc_wide_float",
            "__rcc_wide_field",
            "__rcc_wide_store",
            "__rcc_wide_bits_op",
        ] {
            request(name);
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
    let literal = plain && !PRINTF_USERS.iter().any(|&i| selected[i]);
    let simple_real = real && !SNPRINTF_USERS.iter().any(|&i| selected[i]);
    console &= literal
        && !threads
        && !work.iter().any(|&id| {
            FUNCTIONS[id].name != "printf"
                && !(simple_real && FUNCTIONS[id].name == "snprintf")
                && STREAM_EFFECTS.binary_search(&id).is_ok()
        });
    let mut declarations = String::new();
    let mut bodies = Vec::new();
    while let Some(id) = work.pop() {
        let f = &FUNCTIONS[id];
        scanner |= f.name == "__rcc_unlocked_scan";
        threads |= f.name == "call_once"
            || f.name == "__rcc_tls_register"
            || ["thrd_", "mtx_", "cnd_", "tss_"]
                .iter()
                .any(|p| f.name.starts_with(p));
        declarations.push_str(&source(f.decl, f.body));
        declarations.push_str(";\n");
        let variant = if console && f.name == "__rcc_output" {
            Some(CONSOLE_OUTPUT)
        } else if console && f.name == "__rcc_finish" {
            Some(CONSOLE_FINISH)
        } else if literal && f.name == "printf" {
            Some(if console { CONSOLE_PRINTF } else { FAST_PRINTF })
        } else if simple_real && f.name == "snprintf" {
            Some(if decimal {
                DECIMAL_SNPRINTF
            } else {
                FAST_SNPRINTF
            })
        } else {
            None
        };
        let (body, deps) = if let Some((body, deps)) = variant {
            let specialized = if console && identical && f.name == "printf" {
                format.and_then(|text| printf::specialize(text, body.len()))
            } else {
                None
            };
            (
                Body::Variant(specialized.map_or(Cow::Borrowed(body), Cow::Owned)),
                deps,
            )
        } else {
            (Body::Runtime(f.body, f.end), f.deps)
        };
        bodies.push(Definition { name: f.name, body });
        // Normal termination runs callbacks first, then closes every
        // open stream. Select this even for indirect calls from libc.
        if matches!(f.name, "__rcc_output" | "__rcc_attach" | "freopen") {
            let finish = FUNCTIONS
                .binary_search_by_key(&"__rcc_finish", |f| f.name)
                .unwrap();
            if !selected[finish] {
                selected[finish] = true;
                work.push(finish);
            }
        }
        for &next in deps {
            if !selected[next] {
                selected[next] = true;
                work.push(next);
            }
        }
    }
    let mut prefix = tokens(GLOBALS, 0)?;
    if scanner {
        prefix.extend(tokens(SCANNER, 0)?);
    }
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
