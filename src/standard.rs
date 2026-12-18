//! The single ISO edition targeted by the compiler and both drivers.
use crate::{Result, error};
use alloc::format;
pub const STANDARD: &str = "c23";
pub const VERSION: &str = "202311L";
pub fn standard_option(arg: &str) -> Result<bool> {
    if arg == "-pedantic-errors" {
        return Ok(true);
    }
    if let Some(name) = arg.strip_prefix("-std=") {
        if name == STANDARD {
            return Ok(true);
        }
        return Err(error(0, format!("only -std={STANDARD} is supported")));
    }
    Ok(false)
}
pub(crate) fn keyword(s: &str) -> bool {
    matches!(
        s,
        "inline"
            | "restrict"
            | "_Bool"
            | "_Complex"
            | "_Imaginary"
            | "_Static_assert"
            | "_Alignof"
            | "_Alignas"
            | "_Noreturn"
            | "_Generic"
            | "_Thread_local"
            | "_Atomic"
            | "static_assert"
            | "alignof"
            | "alignas"
            | "bool"
            | "true"
            | "false"
            | "nullptr"
            | "constexpr"
            | "thread_local"
            | "typeof"
            | "typeof_unqual"
            | "_BitInt"
    )
}

// Standard attribute tokens can be bracketed by two underscores.
pub(crate) fn attribute(name: &str) -> &str {
    let plain = name
        .strip_prefix("__")
        .and_then(|v| v.strip_suffix("__"))
        .unwrap_or(name);
    if plain == "_Noreturn" {
        "noreturn"
    } else {
        plain
    }
}
pub(crate) fn standard_attribute(name: &str) -> bool {
    matches!(
        attribute(name),
        "deprecated"
            | "fallthrough"
            | "maybe_unused"
            | "nodiscard"
            | "noreturn"
            | "unsequenced"
            | "reproducible"
    )
}
