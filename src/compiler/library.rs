//! The standard library is C source compiled by this compiler. Include only
//! functions reachable from identifiers in the current translation units.
use super::pp::{Preprocessor, Word, tokens};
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
        "errno.h" => h!("errno.h"),
        "float.h" => h!("float.h"),
        "limits.h" => h!("limits.h"),
        "locale.h" => h!("locale.h"),
        "fenv.h" => h!("fenv.h"),
        "tgmath.h" => include_str!(concat!(env!("OUT_DIR"), "/tgmath.h")),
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

struct RuntimeFunction {
    name: &'static str,
    decl: &'static str,
    body: &'static str,
    deps: &'static [usize],
}
include!(concat!(env!("OUT_DIR"), "/runtime.rs"));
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
    for w in units.iter().flatten() {
        if super::pp::ident(&w.s) {
            match w.s.as_str() {
                "__rcc_bitop" => request("__rcc_bits"),
                "atexit" => {
                    request("atexit");
                    request("__rcc_finish");
                }
                name => request(name),
            }
        }
    }
    let mut declarations = String::new();
    let mut bodies = Vec::new();
    while let Some(id) = work.pop() {
        let f = &FUNCTIONS[id];
        declarations.push_str(f.decl);
        declarations.push_str(";\n");
        bodies.push(f.body);
        for &next in f.deps {
            if !selected[next] {
                selected[next] = true;
                work.push(next);
            }
        }
    }
    let mut pp = Preprocessor::default();
    let mut prefix = pp.process(GLOBALS, "<runtime>", 0)?;
    prefix.extend(tokens("struct timespec {time_t tv_sec;long tv_nsec;};", 0)?);
    prefix.extend(tokens(&declarations, 0)?);
    for t in &mut prefix {
        t.at = 0;
    }
    Ok((prefix, bodies))
}
