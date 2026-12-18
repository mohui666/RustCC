//! The standard library is C source compiled by this compiler. Include only
//! functions reachable from identifiers in the current translation units.
use super::pp::{Preprocessor, Word, tokens};
use crate::{Dialect, Result, Standard};
use Standard::*;
/// Library symbols supplied by the runtime in each language edition.
/// Explicit user declarations can still bind to another translation unit.
fn available(name: &str, std: Standard) -> bool {
    match name {
        "gets" => std < C11,
        "snprintf" | "vsnprintf" | "isblank" | "llabs" | "atoll" | "strtoll" | "strtoull"
        | "_Exit" | "round" | "trunc" | "fmin" | "fmax" | "sqrtf" | "fabsf" => std >= C99,
        "timespec_get" | "quick_exit" | "at_quick_exit" => std >= C11,
        "strdup" | "strndup" | "memccpy" => std >= C23,
        _ => true,
    }
}
pub fn runtime_tokens(source: &str) -> Result<Vec<Word>> {
    let mut words = tokens(source, 0)?;
    for w in &mut words {
        w.dialect = Dialect::strict(C99);
    }
    Ok(words)
}
use alloc::{collections::BTreeSet, string::String, vec::Vec};

pub fn header(name: &str, std: Standard) -> Option<&'static str> {
    macro_rules! h {
        ($file:literal) => {
            include_str!(concat!("../../libc/include/", $file))
        };
    }
    Some(match name {
        "stdint.h" if std >= C99 => h!("stdint.h"),
        "inttypes.h" if std >= C99 => h!("inttypes.h"),
        "stdbool.h" if std >= C99 => h!("stdbool.h"),
        "iso646.h" if std >= C99 => h!("iso646.h"),
        "stdalign.h" if std >= C11 => h!("stdalign.h"),
        "stdnoreturn.h" if std >= C11 => h!("stdnoreturn.h"),
        "assert.h" => h!("assert.h"),
        "ctype.h" => h!("ctype.h"),
        "errno.h" => h!("errno.h"),
        "float.h" => h!("float.h"),
        "limits.h" => h!("limits.h"),
        "locale.h" => h!("locale.h"),
        "math.h" => h!("math.h"),
        "setjmp.h" => h!("setjmp.h"),
        "signal.h" => h!("signal.h"),
        "stdarg.h" => h!("stdarg.h"),
        "stddef.h" => h!("stddef.h"),
        "stdio.h" => h!("stdio.h"),
        "stdlib.h" => h!("stdlib.h"),
        "string.h" => h!("string.h"),
        "time.h" => h!("time.h"),
        _ => return None,
    })
}

const SOURCE: &str = include_str!("../../libc/runtime.c");
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Selection {
    Source,
    Link,
}
pub fn select(units: &[Vec<Word>], selection: Selection) -> Result<(Vec<Word>, Vec<&'static str>)> {
    let mut names = BTreeSet::new();
    for w in units.iter().flatten() {
        if super::pp::ident(&w.s)
            && (selection == Selection::Link || available(&w.s, w.dialect.standard))
        {
            names.insert(w.s.as_str());
        }
    }
    if names.contains("atexit") {
        names.insert("__rcc_finish");
    }
    let mut selected = BTreeSet::new();
    let mut declarations = String::new();
    let mut bodies = Vec::new();
    let mut parts = SOURCE.split("/*@*/");
    let globals = parts.next().unwrap_or("");
    loop {
        let before = selected.len();
        for body in parts.clone() {
            let Some((decl, _)) = body.split_once('{') else {
                continue;
            };
            let Some((prefix, _)) = decl.split_once('(') else {
                continue;
            };
            let name = prefix
                .split_whitespace()
                .last()
                .unwrap_or("")
                .trim_start_matches('*');
            if !names.contains(name) || !selected.insert(name) {
                continue;
            }
            declarations.push_str(decl);
            declarations.push_str(";\n");
            bodies.push(body);
            for word in body.split(|c: char| !c.is_ascii_alphanumeric() && c != '_') {
                if !word.is_empty() {
                    names.insert(word);
                }
            }
        }
        if selected.len() == before {
            break;
        }
    }
    let mut pp = Preprocessor::default();
    let mut prefix = pp.process(globals, "<runtime>", 0)?;
    if selected.contains("timespec_get")
        || units
            .iter()
            .any(|u| u.first().is_some_and(|w| w.dialect.standard >= C11))
    {
        prefix.extend(tokens("struct timespec {time_t tv_sec;long tv_nsec;};", 0)?);
    }
    prefix.extend(tokens(&declarations, 0)?);
    for t in &mut prefix {
        t.at = 0;
        t.dialect = Dialect::strict(C99);
    }
    Ok((prefix, bodies))
}
