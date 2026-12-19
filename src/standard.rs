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
pub(crate) fn keyword(s: &str) -> Option<&'static &'static str> {
    // Shared spellings let the lexer reuse the same immutable string for
    // every occurrence while retaining the original preprocessing token.
    macro_rules! names {
        ($($name:literal),*)=>{match s{$($name=>Some(&$name),)*_=>None}}
    }
    names!(
        "alignas",
        "alignof",
        "auto",
        "bool",
        "break",
        "case",
        "char",
        "const",
        "constexpr",
        "continue",
        "default",
        "do",
        "double",
        "else",
        "enum",
        "extern",
        "false",
        "float",
        "for",
        "goto",
        "if",
        "inline",
        "int",
        "long",
        "nullptr",
        "register",
        "restrict",
        "return",
        "short",
        "signed",
        "sizeof",
        "static",
        "static_assert",
        "struct",
        "switch",
        "thread_local",
        "true",
        "typedef",
        "typeof",
        "typeof_unqual",
        "union",
        "unsigned",
        "void",
        "volatile",
        "while",
        "_Atomic",
        "_BitInt",
        "_Complex",
        "_Decimal128",
        "_Decimal32",
        "_Decimal64",
        "_Generic",
        "_Imaginary",
        "_Noreturn",
        "_Alignas",
        "_Alignof",
        "_Bool",
        "_Static_assert",
        "_Thread_local"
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
