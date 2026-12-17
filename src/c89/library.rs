//! The standard library is C source compiled by this compiler. Include only
//! functions reachable from identifiers in the current translation units.
use super::pp::{Preprocessor, Word, tokens};
use crate::Result;
use alloc::{collections::BTreeSet, string::String, vec::Vec};

pub fn header(name: &str) -> Option<&'static str> {
    macro_rules! h {
        ($file:literal) => {
            include_str!(concat!("../../libc/include/", $file))
        };
    }
    Some(match name {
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
pub fn select(units: &[Vec<Word>]) -> Result<(Vec<Word>, Vec<&'static str>)> {
    let mut names = BTreeSet::new();
    for w in units.iter().flatten() {
        if super::pp::ident(&w.s) {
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
    prefix.extend(tokens(&declarations, 0)?);
    for t in &mut prefix {
        t.at = 0;
    }
    Ok((prefix, bodies))
}
