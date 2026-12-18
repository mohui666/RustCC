//! Translation phases 1-4. Source offsets survive normal macro expansion.
use crate::{Result, error};
use alloc::{
    borrow::ToOwned,
    collections::BTreeMap,
    format,
    string::{String, ToString},
    vec,
    vec::Vec,
};

#[derive(Debug, Clone)]
pub struct Word {
    pub s: String,
    pub at: usize,
    space: bool,
}
impl Word {
    fn new(s: impl Into<String>, at: usize) -> Self {
        Self {
            s: s.into(),
            at,

            space: false,
        }
    }
}
mod unicode;
fn token_name(s: &str) -> bool {
    ident(s) && !s.contains(['"', '\''])
}
fn header_name(s: &str, at: usize) -> Result<&str> {
    let inner = s
        .strip_prefix('"')
        .and_then(|v| v.strip_suffix('"'))
        .filter(|name| !name.contains('"'))
        .or_else(|| {
            s.strip_prefix('<')
                .and_then(|v| v.strip_suffix('>'))
                .filter(|name| !name.contains('>'))
        });
    inner
        .filter(|name| !name.is_empty())
        .ok_or_else(|| error(at, "invalid header name"))
}
fn fixed_macro(s: &str) -> bool {
    matches!(
        s,
        "__STDC_VERSION__"
            | "__STDC_HOSTED__"
            | "__STDC__"
            | "__FILE__"
            | "__LINE__"
            | "__DATE__"
            | "__TIME__"
            | "__STDC_UTF_16__"
            | "__STDC_UTF_32__"
            | "__has_include"
            | "__has_embed"
            | "__has_c_attribute"
    )
}

pub fn ident(s: &str) -> bool {
    s.chars().next().is_some_and(unicode::start)
}
// Translation phases 1 and 2 retain physical offsets for diagnostics.
// CRLF already occupies two bytes of whitespace. Only a spliced newline
// changes offsets, so unspliced files need no additional lookup table.
struct Translated {
    text: String,
    splices: Vec<(usize, usize)>,
}
impl Translated {
    fn original(&self, at: usize) -> usize {
        let i = self.splices.partition_point(|p| p.0 <= at);
        if i == 0 {
            at
        } else {
            at + self.splices[i - 1].1
        }
    }
    fn lex(&self, line: &str, at: usize) -> Result<Vec<Word>> {
        if self.splices.is_empty() {
            return tokens(line, at);
        }
        let mut words = tokens(line, at).map_err(|mut e| {
            e.offset = self.original(e.offset);
            e
        })?;
        for word in &mut words {
            word.at = self.original(word.at);
        }
        Ok(words)
    }
}
fn translate(src: &str) -> Result<Translated> {
    let mut bytes = Vec::with_capacity(src.len());
    let mut splices = Vec::new();
    let raw = src.as_bytes();
    let mut i = 0;
    if src.starts_with('\u{feff}') {
        bytes.extend_from_slice(b"   ");
        i = 3;
    }
    while i < raw.len() {
        if raw[i] == b'\\' && matches!(raw.get(i + 1), Some(b'\r' | b'\n')) {
            i += if raw[i + 1..].starts_with(b"\r\n") {
                3
            } else {
                2
            };
            splices.push((bytes.len(), i - bytes.len()));
            continue;
        }
        bytes.push(if raw[i] == b'\r' && raw.get(i + 1) != Some(&b'\n') {
            b'\n'
        } else {
            raw[i]
        });
        i += 1;
    }
    let mut out = String::from_utf8(bytes).map_err(|_| error(0, "invalid source encoding"))?;
    let mut i = 0;
    let mut quote = 0;
    while i < out.len() {
        let c = out.as_bytes()[i];
        if quote != 0 {
            if c == quote {
                quote = 0;
            } else if c == b'\\' {
                i += 1;
            }
        } else if c == b'\''
            && i > 0
            && out.as_bytes()[i - 1].is_ascii_hexdigit()
            && out.as_bytes().get(i + 1).is_some_and(u8::is_ascii_hexdigit)
        {
            // A digit separator inside a preprocessing number is not a quote.
        } else if c == b'\'' || c == b'"' {
            quote = c;
        } else if out.as_bytes()[i..].starts_with(b"//") {
            let end = out[i..].find('\n').map_or(out.len(), |p| p + i);
            out.replace_range(i..end, &" ".repeat(end - i));
            i = end;
            continue;
        } else if out.as_bytes()[i..].starts_with(b"/*") {
            let end = out[i + 2..].find("*/").ok_or_else(|| {
                error(
                    i + splices.iter().rev().find(|p| p.0 <= i).map_or(0, |p| p.1),
                    "unterminated comment",
                )
            })? + i
                + 4;
            let fill: String = out.as_bytes()[i..end]
                .iter()
                .map(|&b| if b == 10 { '\n' } else { ' ' })
                .collect();
            out.replace_range(i..end, &fill);
            i = end;
            continue;
        }
        i += 1;
    }
    Ok(Translated { text: out, splices })
}
pub fn tokens(line: &str, offset: usize) -> Result<Vec<Word>> {
    let b = line.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    let mut space = false;
    while i < b.len() {
        if b[i].is_ascii_whitespace() {
            space = true;
            i += 1;
            continue;
        }
        let start = i;
        let rest = &line[i..];
        if let Some(prefix) = ["", "L", "u8", "u", "U"].iter().find(|p| {
            rest.strip_prefix(**p)
                .is_some_and(|s| s.starts_with(['"', '\'']))
        }) {
            i += prefix.len();
            let q = b[i];
            i += 1;
            loop {
                if i >= b.len() || b[i] == 10 {
                    return Err(error(offset + start, "unterminated literal"));
                }
                let c = b[i];
                i += 1;
                if c == q {
                    break;
                }
                if c == b'\\' {
                    i += 1;
                }
            }
        } else if ident(rest) || rest.starts_with("\\u") || rest.starts_with("\\U") {
            let (s, len) = unicode::identifier(rest, offset + start)?;
            out.push(Word {
                s,
                at: offset + start,
                space,
            });
            space = false;
            i += len;
            continue;
        } else if b[i].is_ascii_digit()
            || b[i] == b'.' && b.get(i + 1).is_some_and(u8::is_ascii_digit)
        {
            i += 1;
            while i < b.len()
                && (b[i].is_ascii_alphanumeric()
                    || b[i] == b'\''
                    || b[i] == b'.'
                    || matches!(b[i], b'+' | b'-') && matches!(b[i - 1], b'e' | b'E' | b'p' | b'P'))
            {
                i += 1;
            }
        } else if let Some(op) = [
            "%:%:", "<:", ":>", "<%", "%>", "%:", "...", "<<=", ">>=", "##", "->", "++", "--",
            "<<", ">>", "<=", ">=", "==", "!=", "&&", "||", "+=", "-=", "*=", "/=", "%=", "^=",
            "&=", "|=",
        ]
        .iter()
        .find(|op| rest.starts_with(**op))
        {
            i += op.len();
        } else if b[i].is_ascii() {
            i += 1;
        } else {
            return Err(error(offset + start, "invalid identifier character"));
        }
        out.push(Word {
            s: match &line[start..i] {
                "<:" => "[",
                ":>" => "]",
                "<%" => "{",
                "%>" => "}",
                "%:" => "#",
                "%:%:" => "##",
                s => s,
            }
            .into(),
            at: offset + start,

            space,
        });
        space = false;
    }
    Ok(out)
}
mod escape;
pub(crate) use escape::{append_literal, character};

#[derive(Clone)]
struct Definition {
    variadic: bool,
    args: Option<Vec<String>>,
    body: Vec<Word>,
}
#[cfg(target_os = "none")]
type Reader = fn(&str, usize) -> Option<Vec<u8>>;
#[derive(Default)]
pub struct Preprocessor {
    #[cfg(target_os = "none")]
    pub reader: Option<Reader>,
    defs: BTreeMap<String, Definition>,
    pub warnings: Vec<crate::Diagnostic>,
    saved: BTreeMap<String, Vec<Option<Definition>>>,
    pub includes: Vec<String>,
    path: String,
    line: usize,
    lines: Vec<(usize, usize)>,
    pub timestamp: Option<u64>,
}
fn spelling(words: &[Word]) -> String {
    let mut text = String::new();
    for w in words {
        if !text.is_empty() && w.space {
            text.push(' ');
        }
        text.push_str(&w.s);
    }
    text
}
fn quote(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}
fn split_args(t: &[Word], i: &mut usize, at: usize) -> Result<Vec<Vec<Word>>> {
    let mut args = vec![Vec::new()];
    let mut level = 0;
    while let Some(tok) = t.get(*i) {
        *i += 1;
        match tok.s.as_str() {
            ")" if level == 0 => return Ok(args),
            "(" => level += 1,
            ")" => level -= 1,
            "," if level == 0 => {
                args.push(Vec::new());
                continue;
            }
            _ => {}
        }
        let last = args.len() - 1;
        args[last].push(tok.to_owned());
    }
    Err(error(at, "unterminated macro invocation"))
}
mod macros;
mod resource;
impl Preprocessor {
    pub fn new() -> Result<Self> {
        Self::for_target(crate::Target::DEFAULT)
    }
    pub fn for_target(target: crate::Target) -> Result<Self> {
        use crate::{Architecture, OperatingSystem};
        let mut pp = Self::default();
        let arch = match target.architecture() {
            Architecture::Aarch64 if target.is_macos() => {
                "#define __aarch64__ 1\n#define __arm64__ 1\n"
            }
            Architecture::Aarch64 => "#define __aarch64__ 1\n",
            Architecture::Riscv64 => {
                "#define __riscv 1\n#define __riscv_xlen 64\n#define __riscv_flen 64\n#define __riscv_mul 1\n#define __riscv_div 1\n#define __riscv_muldiv 1\n#define __riscv_atomic 1\n#define __riscv_fdiv 1\n#define __riscv_fsqrt 1\n"
            }
            Architecture::X86_64 => "#define __x86_64__ 1\n#define __amd64__ 1\n",
        };
        let os = match target.operating_system() {
            OperatingSystem::Linux => "#define __linux__ 1\n#define __unix__ 1\n",
            OperatingSystem::MacOS => {
                "#define __APPLE__ 1\n#define __MACH__ 1\n#define __unix__ 1\n"
            }
            OperatingSystem::Windows if target.architecture() == Architecture::Aarch64 => {
                "#define _WIN32 1\n#define _WIN64 1\n#define _M_ARM64 1\n"
            }
            OperatingSystem::Windows => "#define _WIN32 1\n#define _WIN64 1\n#define _M_X64 100\n",
            OperatingSystem::RustLinux => "#define __rustlinux__ 1\n",
        };
        pp.process(arch, "<cpu>", 0)?;
        pp.process(os, "<system>", 0)?;
        pp.process("#define __STDC_EMBED_NOT_FOUND__ 0\n#define __STDC_EMBED_FOUND__ 1\n#define __STDC_EMBED_EMPTY__ 2\n","<builtins>",0)?;
        Ok(pp)
    }
    fn stamp(&self, date: bool) -> String {
        let seconds = self.timestamp.unwrap_or_default();
        if !date {
            return quote(&format!(
                "{:02}:{:02}:{:02}",
                seconds / 3600 % 24,
                seconds / 60 % 60,
                seconds % 60
            ));
        }
        let mut days = seconds / 86400;
        let mut year = 1970 + 400 * (days / 146097);
        days %= 146097;
        let leap = |y: u64| {
            u64::from(y.is_multiple_of(4) && (!y.is_multiple_of(100) || y.is_multiple_of(400)))
        };
        while days >= 365 + leap(year) {
            days -= 365 + leap(year);
            year += 1;
        }
        let mut month = 0;
        for n in [31, 28 + leap(year), 31, 30, 31, 30, 31, 31, 30, 31, 30, 31] {
            if days < n {
                break;
            }
            days -= n;
            month += 1;
        }
        let name = [
            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
        ][month];
        quote(&format!("{name} {:2} {year}", days + 1))
    }
    fn expand(&self, t: &[Word], blocked: &mut Vec<String>) -> Result<Vec<Word>> {
        if blocked.len() > 64 {
            return Err(error(0, "macro expansion too deep"));
        }
        let mut out = Vec::new();
        let mut i = 0;
        while let Some(tok) = t.get(i) {
            i += 1;
            let at = tok.at;
            let name = &tok.s;
            if matches!(name.as_str(), "__has_include" | "__has_embed")
                && t.get(i).is_some_and(|w| w.s == "(")
                && t.get(i + 1).is_some_and(|w| w.s == "<")
                && let Some(n) = t[i + 1..].iter().position(|w| w.s == ">")
            {
                let end = i + n + 2;
                out.extend_from_slice(&t[i - 1..end]);
                i = end;
                continue;
            }
            let builtin = match name.as_str() {
                "__LINE__" => Some(
                    self.lines
                        .partition_point(|p| p.0 <= at)
                        .checked_sub(1)
                        .map_or(self.line, |i| self.lines[i].1)
                        .to_string(),
                ),
                "__FILE__" => Some(quote(&self.path)),
                "__STDC_VERSION__" => Some(crate::VERSION.into()),
                "__STDC_HOSTED__" => Some("1".into()),
                "__STDC__" | "__LP64__" | "__STDC_UTF_16__" | "__STDC_UTF_32__" => Some("1".into()),
                "__DATE__" => Some(self.stamp(true)),
                "__TIME__" => Some(self.stamp(false)),
                _ => None,
            };
            if let Some(v) = builtin {
                out.push(Word::new(v, at));
                continue;
            }
            let Some(def) = self.defs.get(name).filter(|_| !blocked.contains(name)) else {
                out.push(tok.to_owned());
                continue;
            };
            let raw = if let Some(params) = &def.args {
                if !t.get(i).is_some_and(|w| w.s == "(") {
                    out.push(tok.to_owned());
                    continue;
                }
                i += 1;
                let mut args = split_args(t, &mut i, at)?;
                if params.is_empty() && args.len() == 1 && args[0].is_empty() {
                    args.clear();
                }
                if def.variadic && args.len() >= params.len() - 1 {
                    let mut tail = Vec::new();
                    for (i, mut arg) in args.split_off(params.len() - 1).into_iter().enumerate() {
                        if i > 0 {
                            tail.push(Word::new(",", at));
                        }
                        tail.append(&mut arg);
                    }
                    args.push(tail);
                }
                if args.len() != params.len() {
                    return Err(error(at, "macro argument count mismatch"));
                }
                args
            } else {
                Vec::new()
            };
            let pasted = if def.args.is_none() && !def.body.iter().any(|w| w.s == "##") {
                let mut words = def.body.clone();
                for w in &mut words {
                    w.at = at;
                }
                words
            } else {
                self.replace(def, raw, blocked, at)?
            };
            blocked.push(name.to_owned());
            let mut expanded = self.expand(&pasted, blocked)?;
            blocked.pop();
            while t.get(i).is_some_and(|w| w.s == "(")
                && expanded.last().is_some_and(|w| {
                    w.s != *name
                        && !blocked.contains(&w.s)
                        && self.defs.get(&w.s).is_some_and(|d| d.args.is_some())
                })
            {
                // A replacement can end with the name of a function macro.
                // Include the invocation from the remaining source in the rescan.
                let start = i;
                i += 1;
                split_args(t, &mut i, at)?;
                let mut call = expanded.split_off(expanded.len() - 1);
                call.extend_from_slice(&t[start..i]);
                expanded.extend(self.expand(&call, blocked)?);
            }
            if let Some(first) = expanded.first_mut() {
                first.space = tok.space;
            }
            out.extend(expanded);
            if out.len() > 500_000 {
                return Err(error(at, "macro expansion limit exceeded"));
            }
        }
        Ok(out)
    }
    fn numbers(&mut self, words: &mut [Word]) -> Result<()> {
        for w in words {
            if !(w.s.as_bytes().first().is_some_and(u8::is_ascii_digit)
                || w.s.starts_with('.') && w.s.as_bytes().get(1).is_some_and(u8::is_ascii_digit))
            {
                continue;
            }
            if w.s.contains('\'') {
                let hex = w.s.starts_with("0x") || w.s.starts_with("0X");
                let digit = |b: &u8| {
                    if hex {
                        b.is_ascii_hexdigit()
                    } else {
                        b.is_ascii_digit()
                    }
                };
                let b = w.s.as_bytes();
                for (i, &ch) in b.iter().enumerate() {
                    if ch == b'\'' && (!digit(&b[i - 1]) || !b.get(i + 1).is_some_and(digit)) {
                        return Err(error(w.at + i, "invalid digit separator"));
                    }
                }
                w.s.retain(|c| c != '\'');
            }
        }
        Ok(())
    }
    fn test(&mut self, t: &[Word]) -> Result<bool> {
        let mut ts = Vec::new();
        let mut i = 0;
        while let Some(w) = t.get(i) {
            i += 1;
            if w.s != "defined" {
                ts.push(w.to_owned());
                continue;
            }
            let paren = t.get(i).is_some_and(|x| x.s == "(");
            i += usize::from(paren);
            let n = t.get(i).ok_or_else(|| error(w.at, "missing name"))?;
            if !token_name(&n.s) {
                return Err(error(n.at, "expected identifier after defined"));
            }
            ts.push(Word::new(if self.defined(&n.s) { "1" } else { "0" }, w.at));
            i += 1;
            if paren {
                if !t.get(i).is_some_and(|x| x.s == ")") {
                    return Err(error(w.at, "expected ')'"));
                }
                i += 1;
            }
        }
        let mut expanded = self.expand(&ts, &mut Vec::new())?;
        {
            expanded = self.probes(expanded)?;
        }
        self.numbers(&mut expanded)?;
        Ok(condition::evaluate(&expanded)?.bits != 0)
    }
    fn defined(&self, n: &str) -> bool {
        self.defs.contains_key(n) || n == "__LP64__" || fixed_macro(n)
    }
    fn flush(&mut self, pending: &mut Vec<Word>, out: &mut Vec<Word>) -> Result<()> {
        if !pending.is_empty() {
            let mut words = self.expand(pending, &mut Vec::new())?;
            self.numbers(&mut words)?;
            if words.iter().any(|w| w.s == "_Pragma") {
                let mut i = 0;
                while let Some(w) = words.get(i) {
                    i += 1;
                    if w.s != "_Pragma" {
                        out.push(w.clone());
                        continue;
                    }
                    let [literal] = resource::group(&words, &mut i, w.at)? else {
                        return Err(error(w.at, "expected pragma string"));
                    };
                    let text = destringize(&literal.s, literal.at)?;
                    self.pragma(&tokens(&text, w.at)?)?;
                }
            } else {
                out.extend(words);
            }
            pending.clear();
        }
        self.lines.clear();
        Ok(())
    }
    pub fn process(&mut self, src: &str, path: &str, depth: usize) -> Result<Vec<Word>> {
        #[cfg(not(target_os = "none"))]
        self.timestamp.get_or_insert_with(|| {
            std::env::var("SOURCE_DATE_EPOCH")
                .ok()
                .and_then(|s| s.parse().ok())
                .unwrap_or_else(|| {
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_secs()
                })
        });
        if depth > 32 {
            return Err(error(0, "include depth exceeded"));
        }
        let orig = core::mem::replace(&mut self.path, path.into());
        let saved = self.line;
        let text = translate(src)?;
        let mut out = Vec::new();
        let mut pending = Vec::new();
        let mut active = true;
        let mut levels: Vec<(bool, bool, bool)> = Vec::new();
        let mut offset = 0;
        let mut splice = 0;
        self.line = 0;
        for line in text.text.split_inclusive('\n') {
            let start = offset;
            offset += line.len();
            let pos = text.original(start);
            self.line += 1;
            let first_line = self.line;
            let first_splice = splice;
            while splice < text.splices.len() && text.splices[splice].0 < offset {
                splice += 1;
                self.line += 1;
            }
            if let Some(s) = line
                .trim_start()
                .strip_prefix('#')
                .or_else(|| line.trim_start().strip_prefix("%:"))
            {
                self.flush(&mut pending, &mut out)?;
                let words = text.lex(s, offset - s.len())?;
                let Some((first, t)) = words.split_first() else {
                    continue;
                };
                let arg = t.first().map_or("", |w| w.s.as_str());
                let cmd = first.s.as_str();
                let checking = active
                    || levels.last().is_some_and(|&(parent, taken, _)| {
                        parent
                            && (matches!(cmd, "else" | "endif")
                                || !taken && matches!(cmd, "elifdef" | "elifndef"))
                    });
                if checking {
                    match cmd {
                        "ifdef" | "ifndef" | "elifdef" | "elifndef" | "undef"
                            if t.len() != 1 || !token_name(arg) =>
                        {
                            return Err(error(pos, "expected one macro name"));
                        }
                        "else" | "endif" if !t.is_empty() => {
                            return Err(error(pos, "unexpected directive operands"));
                        }
                        "define" | "undef"
                            if fixed_macro(arg)
                                || matches!(arg, "defined" | "__VA_ARGS__" | "__VA_OPT__") =>
                        {
                            return Err(error(pos, "reserved macro name"));
                        }
                        _ => {}
                    }
                }
                match cmd {
                    "if" | "ifdef" | "ifndef" => {
                        let pass = active
                            && if cmd == "if" {
                                self.test(t)?
                            } else {
                                self.defined(arg) == (cmd == "ifdef")
                            };
                        levels.push((active, pass, false));
                        active = pass;
                    }
                    "elif" | "elifdef" | "elifndef" | "else" => {
                        let (parent, taken, seen) = levels
                            .last_mut()
                            .ok_or_else(|| error(pos, "unmatched conditional"))?;
                        if *seen {
                            return Err(error(pos, "directive after #else"));
                        }
                        *seen = cmd == "else";
                        active = *parent
                            && !*taken
                            && (*seen
                                || if cmd == "elif" {
                                    self.test(t)?
                                } else {
                                    self.defined(arg) == (cmd == "elifdef")
                                });
                        *taken |= active;
                    }
                    "endif" => {
                        active = levels
                            .pop()
                            .ok_or_else(|| error(pos, "unmatched #endif"))?
                            .0
                    }
                    _ if !active => {}
                    "define" => {
                        if !token_name(arg) {
                            return Err(error(pos, "invalid macro name"));
                        }
                        let mut i = 1;
                        let mut variadic = false;
                        let args = if t.get(i).is_some_and(|w| w.s == "(" && !w.space) {
                            i += 1;
                            let mut params = Vec::new();
                            while !t.get(i).is_some_and(|w| w.s == ")") {
                                if t.get(i).is_some_and(|w| w.s == "...") {
                                    if !t.get(i + 1).is_some_and(|w| w.s == ")") {
                                        return Err(error(
                                            pos,
                                            "ellipsis must end macro parameters",
                                        ));
                                    }

                                    variadic = true;
                                    params.push("__VA_ARGS__".into());
                                    i += 1;
                                    break;
                                }
                                let Some(w) = t.get(i).filter(|w| {
                                    token_name(&w.s)
                                        && !matches!(w.s.as_str(), "__VA_ARGS__" | "__VA_OPT__")
                                }) else {
                                    return Err(error(pos, "invalid macro parameter"));
                                };
                                if params.contains(&w.s) {
                                    return Err(error(pos, "duplicate macro parameter"));
                                }
                                params.push(w.s.to_owned());
                                i += 1;
                                if t.get(i).is_some_and(|w| w.s == ",") {
                                    i += 1;
                                    if t.get(i).is_some_and(|w| w.s == ")") {
                                        return Err(error(pos, "missing macro parameter"));
                                    }
                                } else if !t.get(i).is_some_and(|w| w.s == ")") {
                                    return Err(error(
                                        pos,
                                        "expected comma or closing parenthesis",
                                    ));
                                }
                            }
                            i += 1;
                            Some(params)
                        } else {
                            None
                        };
                        self.define(
                            arg,
                            pos,
                            Definition {
                                args,
                                variadic,
                                body: t[i..].to_vec(),
                            },
                        )?;
                    }
                    "undef" => {
                        self.defs.remove(arg);
                    }
                    "warning" => {
                        self.warnings.push(error(pos, spelling(t)));
                    }
                    "error" => return Err(error(pos, spelling(t))),
                    "pragma" => self.pragma(t)?,
                    "line" => {
                        let t = self.expand(t, &mut Vec::new())?;
                        let arg = t.first().map_or("", |w| &w.s);
                        if t.len() > 2 || !arg.bytes().all(|b| b.is_ascii_digit()) {
                            return Err(error(pos, "bad #line"));
                        }
                        self.line = arg
                            .parse::<usize>()
                            .ok()
                            .filter(|n| (1..=2147483647).contains(n))
                            .ok_or_else(|| error(pos, "bad #line"))?
                            - 1;
                        if let Some(file) = t.get(1) {
                            self.path = destringize(&file.s, pos)?;
                        }
                    }
                    "embed" => {
                        let spec = self.resource_tokens(t)?;
                        self.resource(&spec, pos, Some(&mut out))?;
                    }
                    "include" => {
                        let spec = spelling(&self.resource_tokens(t)?);
                        let name = header_name(&spec, pos)?;
                        if let Some((file, bytes)) =
                            self.external(name, spec.starts_with('"'), usize::MAX, pos)?
                        {
                            let input = core::str::from_utf8(&bytes)
                                .map_err(|_| error(pos, "invalid UTF-8 header"))?;
                            out.extend(self.process(input, &file, depth + 1)?);
                        } else if let Some(header) = super::library::header(name) {
                            let mut v = self.process(header, name, depth + 1)?;
                            for w in &mut v {
                                w.at = pos;
                            }
                            out.extend(v);
                        } else {
                            return Err(error(pos, format!("header not found: {name}")));
                        }
                    }
                    _ => return Err(error(pos, "unknown preprocessing directive")),
                }
            } else if active {
                self.lines.push((pos, first_line));
                for (i, &(at, removed)) in text.splices[first_splice..splice].iter().enumerate() {
                    self.lines.push((at + removed, first_line + i + 1));
                }
                let words = text.lex(line, start)?;
                pending.extend(words);
            }
        }
        self.flush(&mut pending, &mut out)?;
        if !levels.is_empty() {
            return Err(error(src.len(), "missing #endif"));
        }
        self.path = orig;
        self.line = saved;
        Ok(out)
    }
}
fn destringize(token: &str, at: usize) -> Result<String> {
    let s = token
        .strip_prefix("u8")
        .or_else(|| token.strip_prefix(['u', 'U', 'L']))
        .unwrap_or(token);
    let body = s
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .ok_or_else(|| error(at, "expected pragma string"))?;
    let mut chars = body.chars().peekable();
    let mut out = String::new();
    while let Some(c) = chars.next() {
        if c == '\\' && matches!(chars.peek(), Some('"' | '\\')) {
            out.push(chars.next().unwrap());
        } else {
            out.push(c);
        }
    }
    Ok(out)
}
impl Preprocessor {
    fn pragma(&mut self, t: &[Word]) -> Result<()> {
        let Some(first) = t.first() else {
            return Ok(());
        };
        match first.s.as_str() {
            "push_macro" | "pop_macro" if t.len() == 4 && t[1].s == "(" && t[3].s == ")" => {
                let name = destringize(&t[2].s, first.at)?;
                let stack = self.saved.entry(name.clone()).or_default();
                if first.s == "push_macro" {
                    stack.push(self.defs.get(&name).cloned());
                } else if let Some(def) = stack.pop() {
                    if let Some(v) = def {
                        self.defs.insert(name, v);
                    } else {
                        self.defs.remove(&name);
                    }
                }
            }
            "STDC"
                if t.get(1).is_some_and(|p| {
                    matches!(
                        p.s.as_str(),
                        "FENV_ACCESS" | "FP_CONTRACT" | "CX_LIMITED_RANGE"
                    )
                }) && (t.len() != 3 || !matches!(t[2].s.as_str(), "ON" | "OFF" | "DEFAULT")) =>
            {
                return Err(error(first.at, "invalid STDC pragma switch"));
            }
            _ => {}
        }
        Ok(())
    }
}
mod condition;
pub fn number(s: &str) -> Option<u64> {
    let digits = s.trim_end_matches(['l', 'L', 'u', 'U']);
    let suffix = &s[digits.len()..];
    let rank = suffix
        .strip_prefix(['u', 'U'])
        .or_else(|| suffix.strip_suffix(['u', 'U']))
        .unwrap_or(suffix);
    if !matches!(rank, "" | "l" | "L" | "ll" | "LL") {
        return None;
    }
    if digits.starts_with("0b") || digits.starts_with("0B") {
        u64::from_str_radix(&digits[2..], 2).ok()
    } else if digits.starts_with("0X") || digits.starts_with("0x") {
        u64::from_str_radix(&digits[2..], 16).ok()
    } else if digits.starts_with('0') {
        u64::from_str_radix(digits, 8).ok()
    } else {
        digits.parse().ok()
    }
}
pub fn precedence(s: &str) -> u8 {
    match s {
        "?" => 2,
        "||" => 3,
        "&&" => 4,
        "|" => 5,
        "^" => 6,
        "&" => 7,
        "==" | "!=" => 8,
        "<" | ">" | "<=" | ">=" => 9,
        "<<" | ">>" => 10,
        "+" | "-" => 11,
        "*" | "/" | "%" => 12,
        _ => 0,
    }
}

// Convert hexadecimal significands directly in base two. Count discarded
// bits for round-to-nearest-even, including subnormal results.
pub fn hex_float(s: &str, single: bool) -> Option<i64> {
    let (fraction, bias) = if single { (23, 127) } else { (52, 1023) };
    let (mant, exp) = s.split_once(['p', 'P'])?;
    let mut power = exp.parse::<i32>().ok()? as i64;
    let mut point = false;
    let mut digits = false;
    let mut bits = 0u64;
    let mut sticky = false;
    for c in mant.chars() {
        if c == '.' && !point {
            point = true;
            continue;
        }
        let d = u64::from(c.to_digit(16)?);
        digits = true;
        if point {
            power -= 4;
        }
        if bits >> 60 == 0 {
            bits = (bits << 4) | d;
        } else {
            power += 4;
            sticky |= d != 0;
        }
    }
    if !digits {
        return None;
    }
    if bits == 0 {
        return Some(0);
    }
    let high = 63 - i64::from(bits.leading_zeros());
    let exponent = power + high;
    if exponent > bias {
        return Some((2 * bias + 1) << fraction);
    }
    if exponent < -bias - fraction {
        return Some(0);
    }
    let target = exponent.max(1 - bias);
    let shift = target - fraction - power;
    let value = if shift > 0 {
        let wide = u128::from(bits);
        let q = (wide >> shift) as u64;
        let half = 1u128 << (shift - 1);
        let tail = wide & ((half << 1) - 1);
        q + u64::from(tail > half || tail == half && (sticky || q & 1 != 0))
    } else {
        bits << (-shift)
    };
    Some(((target + bias - 1) << fraction) + value as i64)
}
