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

mod locations;
pub use locations::SourceMap;
mod spelling;
use spelling::Spelling;
#[derive(Debug, Clone)]
pub struct Word {
    pub s: Spelling,
    pub at: usize,
    space: bool,
    hidden: bool,
    pub(super) suppressed: bool,
}
impl Word {
    fn new(s: impl Into<Spelling>, at: usize) -> Self {
        Self {
            s: s.into(),
            at,

            space: false,
            hidden: false,
            suppressed: false,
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
            | "__STDC_EMBED_NOT_FOUND__"
            | "__STDC_EMBED_FOUND__"
            | "__STDC_EMBED_EMPTY__"
            | "__has_include"
            | "__has_embed"
            | "__has_c_attribute"
    )
}

fn reserved_macro(s: &str) -> bool {
    fixed_macro(s)
        || matches!(
            s,
            "defined"
                | "__VA_ARGS__"
                | "__VA_OPT__"
                | "__STDC_ISO_10646__"
                | "__STDC_MB_MIGHT_NEQ_WC__"
                | "__STDC_ANALYZABLE__"
                | "__STDC_IEC_60559_BFP__"
                | "__STDC_IEC_559__"
                | "__STDC_IEC_60559_DFP__"
                | "__STDC_IEC_60559_COMPLEX__"
                | "__STDC_IEC_60559_TYPES__"
                | "__STDC_IEC_559_COMPLEX__"
                | "__STDC_LIB_EXT1__"
                | "__STDC_NO_ATOMICS__"
                | "__STDC_NO_COMPLEX__"
                | "__STDC_NO_THREADS__"
                | "__STDC_NO_VLA__"
        )
}

fn validate_plain_tokens(words: &[Word]) -> Result<()> {
    if let Some(w) = words
        .iter()
        .find(|w| matches!(w.s.as_str(), "__VA_ARGS__" | "__VA_OPT__"))
    {
        return Err(error(w.at, format!("{} outside variadic macro", w.s)));
    }
    Ok(())
}

pub fn ident(s: &str) -> bool {
    s.chars().next().is_some_and(unicode::start)
}
// Translation phases 1 and 2 retain physical offsets for diagnostics.
// CRLF already occupies two bytes of whitespace. Only a spliced newline
// changes offsets, so unspliced files need no additional lookup table.
struct Translated {
    base: usize,
    text: String,
    splices: Vec<(usize, usize)>,
}
impl Translated {
    fn original(&self, at: usize) -> usize {
        let i = self.splices.partition_point(|p| p.0 <= at);
        self.base + at + if i == 0 { 0 } else { self.splices[i - 1].1 }
    }
    // A leading splice belongs to the following logical line. Its
    // diagnostic origin precedes all bytes removed from that line.
    fn line_origin(&self, at: usize, splice: usize) -> usize {
        self.base + at + self.splices[..splice].last().map_or(0, |p| p.1)
    }
    fn lex(
        &self,
        line: &str,
        at: usize,
        first_splice: usize,
        last_splice: usize,
        out: &mut Vec<Word>,
    ) -> Result<()> {
        if last_splice == first_splice {
            let delta = if first_splice == 0 {
                0
            } else {
                self.splices[first_splice - 1].1
            };
            return tokenize(line, self.base + at + delta, out);
        }
        let start = out.len();
        tokenize(line, at, out).map_err(|mut e| {
            e.offset = self.original(e.offset);
            e
        })?;
        let mut i = first_splice;
        for word in &mut out[start..] {
            while i < last_splice && self.splices[i].0 <= word.at {
                i += 1
            }
            word.at += self.base;
            if i != 0 {
                word.at += self.splices[i - 1].1;
            }
        }
        Ok(())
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
    // Replace comment bytes in place. Keep the physical span and newlines
    // so every following diagnostic still maps to the original source.
    let mut i = 0;
    let mut quote = 0;
    while i < bytes.len() {
        let c = bytes[i];
        if quote != 0 {
            if c == quote || c == b'\n' {
                quote = 0
            } else if c == b'\\' {
                i += 1
            }
        } else if c == b'\''
            && i > 0
            && bytes[i - 1].is_ascii_hexdigit()
            && bytes.get(i + 1).is_some_and(u8::is_ascii_hexdigit)
            && !bytes[..i].ends_with(b"u8")
        {
            // A digit separator inside a preprocessing number is not a quote.
        } else if c == b'\'' || c == b'"' {
            quote = c
        } else if c == b'/' && bytes.get(i + 1) == Some(&b'/') {
            while i < bytes.len() && bytes[i] != b'\n' {
                bytes[i] = b' ';
                i += 1
            }
            continue;
        } else if c == b'/' && bytes.get(i + 1) == Some(&b'*') {
            let start = i;
            i += 2;
            while i + 1 < bytes.len() && (bytes[i] != b'*' || bytes[i + 1] != b'/') {
                i += 1
            }
            if i + 1 >= bytes.len() {
                let delta = splices
                    .iter()
                    .rev()
                    .find(|p| p.0 <= start)
                    .map_or(0, |p| p.1);
                return Err(error(start + delta, "unterminated comment"));
            }
            i += 2;
            for b in &mut bytes[start..i] {
                if *b != b'\n' {
                    *b = b' '
                }
            }
            continue;
        }
        i += 1;
    }
    let text = String::from_utf8(bytes).map_err(|_| error(0, "invalid source encoding"))?;
    Ok(Translated {
        base: 0,
        text,
        splices,
    })
}
pub fn tokens(line: &str, offset: usize) -> Result<Vec<Word>> {
    let mut out = Vec::new();
    tokenize(line, offset, &mut out)?;
    Ok(out)
}
fn tokenize(line: &str, offset: usize, out: &mut Vec<Word>) -> Result<()> {
    let b = line.as_bytes();
    let mut i = 0;
    let mut space = false;
    while i < b.len() {
        if b[i].is_ascii_whitespace() || b[i] == 0x0b {
            space = true;
            i += 1;
            continue;
        }
        let start = i;
        let rest = &line[i..];
        let prefix = match &b[i..] {
            [b'"' | b'\'', ..] => Some(0),
            [b'L' | b'u' | b'U', b'"' | b'\'', ..] => Some(1),
            [b'u', b'8', b'"' | b'\'', ..] => Some(2),
            _ => None,
        };
        if let Some(width) = prefix {
            i += width;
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
                hidden: false,
                suppressed: false,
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
        } else if b[i].is_ascii() {
            i += match &b[i..] {
                [b'%', b':', b'%', b':', ..] => 4,
                [b'.', b'.', b'.', ..] | [b'<', b'<', b'=', ..] | [b'>', b'>', b'=', ..] => 3,
                [
                    b'<' | b'>' | b'!' | b'=' | b'+' | b'-' | b'*' | b'/' | b'%' | b'^' | b'&'
                    | b'|',
                    b'=',
                    ..,
                ]
                | [b'<', b':' | b'%' | b'<', ..]
                | [b'%', b'>' | b':', ..]
                | [b':', b'>', ..]
                | [b'-', b'>' | b'-', ..]
                | [b'>', b'>', ..]
                | [b'+', b'+', ..]
                | [b'#', b'#', ..]
                | [b'&', b'&', ..]
                | [b'|', b'|', ..] => 2,
                _ => 1,
            };
        } else {
            return Err(error(offset + start, "invalid identifier character"));
        }
        out.push(Word {
            s: Spelling::punctuator(&line[start..i]),
            at: offset + start,
            space,
            hidden: false,
            suppressed: false,
        });
        space = false;
    }
    Ok(())
}
mod escape;
pub(crate) use escape::{append_literal, character};

#[derive(Clone)]
struct Definition {
    variadic: bool,
    args: Option<Vec<Spelling>>,
    body: Vec<Word>,
}
// Save line mappings and conditional inclusion separately for each file.
// Logical names from #line never change the directory for quoted includes.
struct Source {
    text: Translated,
    offset: usize,
    splice: usize,
    levels: Vec<(bool, bool, bool)>,
    active: bool,
    mark: usize,
    identity: String,
    rebase: Option<(usize, usize)>,
}
impl Source {
    fn new(src: &str, file: &str, mark: usize, rebase: Option<(usize, usize)>) -> Result<Self> {
        let text = translate(src)?;
        // Only a file with outgoing includes can participate in a cycle.
        // Resolve file aliases after line splicing.
        #[cfg(not(target_os = "none"))]
        let identity = if rebase.is_some() || !text.text.contains("include") {
            file.into()
        } else {
            std::fs::canonicalize(file)
                .map_or_else(|_| file.into(), |p| p.to_string_lossy().into_owned())
        };
        #[cfg(target_os = "none")]
        let identity = file
            .split('/')
            .filter(|s| !s.is_empty() && *s != ".")
            .collect::<Vec<_>>()
            .join("/");
        Ok(Self {
            text,
            offset: 0,
            splice: 0,
            levels: Vec::new(),
            active: true,
            mark,
            identity,
            rebase,
        })
    }
}

impl PartialEq for Definition {
    fn eq(&self, other: &Self) -> bool {
        (match (&self.args, &other.args) {
            (None, None) => true,
            (Some(a), Some(b)) => a
                .iter()
                .map(Spelling::original)
                .eq(b.iter().map(Spelling::original)),
            _ => false,
        }) && self.variadic == other.variadic
            && self.body.len() == other.body.len()
            && self
                .body
                .iter()
                .zip(&other.body)
                .enumerate()
                .all(|(i, (a, b))| {
                    a.s.original() == b.s.original() && (i == 0 || a.space == b.space)
                })
    }
}
#[cfg(target_os = "none")]
type Reader = fn(&str, usize) -> Option<Vec<u8>>;
#[derive(Default)]
pub struct Preprocessor {
    #[cfg(target_os = "none")]
    pub reader: Option<Reader>,
    defs: BTreeMap<String, Definition>,
    suppressed: alloc::collections::BTreeSet<String>,
    pub warnings: Vec<crate::Diagnostic>,
    saved: BTreeMap<String, Vec<Option<Definition>>>,
    pub includes: Vec<String>,
    // The presumed file name is kept as a string literal token. This
    // preserves numeric escapes in #line without double-escaping them.
    file_literal: String,
    file: String,
    changes: Vec<(String, Option<Definition>)>,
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
        text.push_str(w.s.original());
    }
    text
}
fn stringize(words: &[Word]) -> String {
    let mut text = String::from("\"");
    for (i, w) in words.iter().enumerate() {
        if i > 0 && w.space {
            text.push(' ');
        }
        let s = w.s.original();
        if s.ends_with(['"', '\'']) {
            for c in s.chars() {
                if matches!(c, '"' | '\\') {
                    text.push('\\');
                }
                text.push(c);
            }
        } else {
            text.push_str(s);
        }
    }
    text.push('"');
    text
}
fn quote(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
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
        pp.process(arch, "<cpu>")?;
        pp.process(os, "<system>")?;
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
    fn numbers(words: &mut [Word]) -> Result<()> {
        for w in words {
            if !(w.s.as_bytes().first().is_some_and(u8::is_ascii_digit)
                || w.s.starts_with('.') && w.s.as_bytes().get(1).is_some_and(u8::is_ascii_digit))
            {
                continue;
            }
            if w.s.contains('\'') {
                let hex = w.s.starts_with("0x") || w.s.starts_with("0X");
                let b = w.s.as_bytes();
                // The exponent of a hexadecimal float is decimal.
                let mut hexadecimal = hex;
                for (i, &ch) in b.iter().enumerate() {
                    if matches!(ch, b'p' | b'P') {
                        hexadecimal = false;
                    }
                    let digit = |b: &u8| {
                        if hexadecimal {
                            b.is_ascii_hexdigit()
                        } else {
                            b.is_ascii_digit()
                        }
                    };
                    if ch == b'\'' && (!digit(&b[i - 1]) || !b.get(i + 1).is_some_and(digit)) {
                        return Err(error(w.at + i, "invalid digit separator"));
                    }
                }
                w.s = w.s.replace('\'', "").into();
            }
        }
        Ok(())
    }
    fn test(&mut self, t: &[Word]) -> Result<bool> {
        let mut ts = Vec::new();
        let mut i = 0;
        while let Some(w) = t.get(i) {
            i += 1;
            if matches!(w.s.as_str(), "__has_include" | "__has_embed")
                && t.get(i).is_some_and(|v| v.s == "(")
            {
                // In particular, do not consume a forbidden "defined" in
                // the limit parameter as a top-level conditional operator.
                let begin = i - 1;
                resource::group(t, &mut i, w.at)?;
                ts.extend_from_slice(&t[begin..i]);
                continue;
            }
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
        let mut expanded = self.expand(ts)?;
        {
            expanded = self.probes(expanded)?;
        }
        Self::numbers(&mut expanded)?;
        Ok(condition::evaluate(&expanded)?.bits != 0)
    }
    fn defined(&self, n: &str) -> bool {
        self.defs.contains_key(n) || n == "__LP64__" || fixed_macro(n)
    }
    fn flush(&mut self, pending: &mut Vec<Word>, out: &mut Vec<Word>) -> Result<()> {
        if !pending.is_empty() {
            validate_plain_tokens(pending)?;
            let mut words = self.expand(core::mem::take(pending))?;
            Self::numbers(&mut words)?;
            if !self.suppressed.is_empty() {
                for w in &mut words {
                    w.suppressed = self.suppressed.contains(w.s.as_str());
                }
            }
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
                    self.pragma(&tokens(&text, w.at)?, out)?;
                }
            } else {
                out.extend(words);
            }
        }
        self.lines.clear();
        Ok(())
    }
    // A guarded self-include is valid if a definition has changed since
    // entry. Compare the original state of just the affected names. A
    // define/undef cycle with no net change cannot make progress either.
    fn same_macros(&self, mark: usize) -> bool {
        let mut seen = alloc::collections::BTreeSet::new();
        self.changes[mark..]
            .iter()
            .all(|(name, old)| !seen.insert(name) || old.as_ref() == self.defs.get(name))
    }
    pub fn process(&mut self, src: &str, path: &str) -> Result<Vec<Word>> {
        self.process_source(Source::new(src, path, 0, None)?, path, None)
    }
    fn process_source(
        &mut self,
        mut source: Source,
        path: &str,
        mut map: Option<&mut SourceMap>,
    ) -> Result<Vec<Word>> {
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
        self.file = path.into();
        self.file_literal = quote(path);
        self.line = 0;
        self.lines.clear();
        self.changes.clear();
        let mut parents: Vec<(Source, String, String, usize)> = Vec::new();
        let mut out: Vec<Word> = Vec::new();
        let mut pending = Vec::new();
        loop {
            let text = &source.text;
            let start = source.offset;
            let Some(line) = text.text[start..].split_inclusive('\n').next() else {
                self.flush(&mut pending, &mut out)?;
                if !source.levels.is_empty() {
                    return Err(error(text.original(start), "missing #endif"));
                }
                if let Some((base, at)) = source.rebase {
                    for w in &mut out[base..] {
                        w.at = at;
                    }
                }
                if let Some(saved) = parents.pop() {
                    (source, self.file, self.file_literal, self.line) = saved;
                    continue;
                }
                self.changes.clear();
                return Ok(out);
            };
            source.offset += line.len();
            let offset = source.offset;
            let pos = text.original(start);
            self.line += 1;
            let first_line = self.line;
            let first_splice = source.splice;
            while source.splice < text.splices.len() && text.splices[source.splice].0 < offset {
                source.splice += 1;
                self.line += 1;
            }
            if let Some(s) = line
                .trim_start()
                .strip_prefix('#')
                .or_else(|| line.trim_start().strip_prefix("%:"))
            {
                self.flush(&mut pending, &mut out)?;
                let mut words = Vec::new();
                text.lex(s, offset - s.len(), first_splice, source.splice, &mut words)?;
                let Some((first, t)) = words.split_first() else {
                    continue;
                };
                let arg = t.first().map_or("", |w| w.s.as_str());
                let cmd = first.s.as_str();
                let checking = source.active
                    || source.levels.last().is_some_and(|&(parent, taken, _)| {
                        parent
                            && (matches!(cmd, "else" | "endif")
                                || !taken && matches!(cmd, "elifdef" | "elifndef"))
                    });
                if checking {
                    if !matches!(cmd, "define" | "undef" | "include" | "embed") {
                        validate_plain_tokens(t)?;
                    }
                    match cmd {
                        "ifdef" | "ifndef" | "elifdef" | "elifndef" | "undef"
                            if t.len() != 1 || !token_name(arg) =>
                        {
                            return Err(error(pos, "expected one macro name"));
                        }
                        "else" | "endif" if !t.is_empty() => {
                            return Err(error(pos, "unexpected directive operands"));
                        }
                        "define" | "undef" if reserved_macro(arg) => {
                            return Err(error(pos, "reserved macro name"));
                        }
                        _ => {}
                    }
                }
                match cmd {
                    "if" | "ifdef" | "ifndef" => {
                        let pass = source.active
                            && if cmd == "if" {
                                self.test(t)?
                            } else {
                                self.defined(arg) == (cmd == "ifdef")
                            };
                        source.levels.push((source.active, pass, false));
                        source.active = pass;
                    }
                    "elif" | "elifdef" | "elifndef" | "else" => {
                        let (parent, taken, seen) = source
                            .levels
                            .last_mut()
                            .ok_or_else(|| error(pos, "unmatched conditional"))?;
                        if *seen {
                            return Err(error(pos, "directive after #else"));
                        }
                        *seen = cmd == "else";
                        source.active = *parent
                            && !*taken
                            && (*seen
                                || if cmd == "elif" {
                                    self.test(t)?
                                } else {
                                    self.defined(arg) == (cmd == "elifdef")
                                });
                        *taken |= source.active;
                    }
                    "endif" => {
                        source.active = source
                            .levels
                            .pop()
                            .ok_or_else(|| error(pos, "unmatched #endif"))?
                            .0
                    }
                    _ if !source.active => {}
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
                                params.push(w.s.clone());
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
                        if args.is_none() && t.get(i).is_some_and(|w| !w.space) {
                            return Err(error(t[i].at, "expected whitespace after macro name"));
                        }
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
                        if super::parser::standard_rounding_call(arg) {
                            self.suppressed.insert(arg.into());
                        }
                        if let Some(old) = self.defs.remove(arg) {
                            self.changes.push((arg.into(), Some(old)));
                        }
                    }
                    "warning" => {
                        self.warnings.push(error(pos, spelling(t)));
                    }
                    "error" => return Err(error(pos, spelling(t))),
                    "pragma" => self.pragma(t, &mut out)?,
                    "line" => {
                        let mut t = self.expand(t.to_vec())?;
                        Self::numbers(&mut t)?;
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
                        let mut decoded = Vec::new();
                        if let Some(file) = t.get(1) {
                            if !file.s.starts_with('"') {
                                return Err(error(
                                    file.at,
                                    "#line requires a character string literal",
                                ));
                            }
                            append_literal(&file.s, file.at, 1, &mut decoded)?;
                            self.file_literal = file.s.to_string();
                        }
                        if source.rebase.is_none()
                            && let Some(map) = map.as_deref_mut()
                        {
                            map.set_line(
                                text.line_origin(offset, source.splice),
                                self.line + 1,
                                t.get(1).map(|_| decoded.as_slice()),
                            );
                        }
                    }
                    "embed" => {
                        let spec = self.resource_tokens(t)?;
                        self.resource(&spec, pos, Some(&mut out))?;
                    }
                    "include" => {
                        let spec = spelling(&self.resource_tokens(t)?);
                        let name = header_name(&spec, pos)?;
                        let (file, next) = if let Some((file, bytes)) =
                            self.external(name, spec.starts_with('"'), usize::MAX, pos)?
                        {
                            let input = String::from_utf8(bytes)
                                .map_err(|_| error(pos, "invalid UTF-8 header"))?;
                            let next = if let Some(map) = map.as_deref_mut() {
                                map.add(&file, input, self.changes.len())?
                            } else {
                                Source::new(&input, &file, self.changes.len(), None)?
                            };
                            (file, next)
                        } else if let Some(header) = super::library::header(name) {
                            (
                                name.into(),
                                Source::new(
                                    header,
                                    name,
                                    self.changes.len(),
                                    Some((out.len(), pos)),
                                )?,
                            )
                        } else {
                            return Err(error(pos, format!("header not found: {name}")));
                        };
                        for previous in
                            core::iter::once(&source).chain(parents.iter().rev().map(|p| &p.0))
                        {
                            if previous.identity == next.identity && self.same_macros(previous.mark)
                            {
                                return Err(error(pos, format!("recursive include: {name}")));
                            }
                        }
                        let old_file = core::mem::replace(&mut self.file, file.clone());
                        let old_path = core::mem::replace(&mut self.file_literal, quote(&file));
                        parents.push((source, old_file, old_path, self.line));
                        self.line = 0;
                        source = next;
                    }
                    _ => return Err(error(pos, "unknown preprocessing directive")),
                }
            } else if source.active {
                self.lines
                    .push((text.line_origin(start, first_splice), first_line));
                for (i, &(at, removed)) in
                    text.splices[first_splice..source.splice].iter().enumerate()
                {
                    self.lines
                        .push((text.base + at + removed, first_line + i + 1));
                }
                let first = pending.len();
                text.lex(line, start, first_splice, source.splice, &mut pending)?;
                // Physical newlines between macro argument tokens count as
                // whitespace for #. Spliced newlines were removed in phase 2.
                if first != 0
                    && let Some(word) = pending.get_mut(first)
                {
                    word.space = true;
                }
            }
        }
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
    fn pragma(&mut self, t: &[Word], out: &mut Vec<Word>) -> Result<()> {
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
                    let old = if let Some(v) = def {
                        self.defs.insert(name.clone(), v)
                    } else {
                        self.defs.remove(&name)
                    };
                    self.changes.push((name, old));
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
            "STDC"
                if t.get(1)
                    .is_some_and(|w| matches!(w.s.as_str(), "FENV_ACCESS" | "FENV_ROUND")) =>
            {
                if t[1].s == "FENV_ROUND"
                    && (t.len() != 3
                        || !matches!(
                            t[2].s.as_str(),
                            "FE_TONEAREST"
                                | "FE_DOWNWARD"
                                | "FE_UPWARD"
                                | "FE_TOWARDZERO"
                                | "FE_DYNAMIC"
                        ))
                {
                    return Err(error(first.at, "invalid FENV_ROUND direction"));
                }
                // Keep lexical placement, including _Pragma in macros. The
                // newline also keeps -E output valid for a second translation.
                out.push(Word::new(
                    format!("\n#pragma STDC {} {}\n", t[1].s, t[2].s),
                    first.at,
                ));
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

// Preserve guard and sticky bits for all supported rounding modes.
pub fn hex_float(s: &str, k: super::ir::K, mode: i64) -> Option<i64> {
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
    Some(super::ir::float::hex(k, bits, power, sticky, mode))
}
