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
pub fn ident(s: &str) -> bool {
    s.chars()
        .next()
        .is_some_and(|x| x.is_alphabetic() || x == '_')
}
fn translate(src: &str) -> Result<String> {
    let mut bytes = Vec::with_capacity(src.len());
    let mut raw = src.as_bytes();
    while let Some((&b, tail)) = raw.split_first() {
        if b != 13 {
            bytes.push(b);
        }
        raw = tail;
    }
    let mut out = String::from_utf8(bytes)
        .map_err(|_| error(0, "invalid source encoding"))?
        .replace("\\\n", "");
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
            let end = out[i + 2..]
                .find("*/")
                .ok_or_else(|| error(i, "unterminated comment"))?
                + i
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
    Ok(out)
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
        } else if ident(rest) {
            for c in rest
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
            {
                i += c.len_utf8();
            }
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
            return Err(error(offset + start, "unexpected character"));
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
pub fn decode(s: &str, at: usize) -> Result<Vec<u8>> {
    let s = s
        .strip_prefix("u8")
        .or_else(|| s.strip_prefix(['L', 'u', 'U']))
        .unwrap_or(s);
    if s.len() < 2 {
        return Err(error(at, "invalid literal"));
    }
    let mut out = Vec::new();
    let mut it = s[1..s.len() - 1].bytes().peekable();
    while let Some(b) = it.next() {
        if b != b'\\' {
            out.push(b);
            continue;
        }
        let x = it.next().ok_or_else(|| error(at, "missing escape"))?;
        if matches!(x, b'u' | b'U') {
            let mut n = 0u32;
            for _ in 0..if x == b'u' { 4 } else { 8 } {
                n = (n << 4)
                    | it.next()
                        .and_then(|b| char::from(b).to_digit(16))
                        .ok_or_else(|| error(at, "invalid universal character name"))?;
            }
            let ch = char::from_u32(n).ok_or_else(|| error(at, "invalid Unicode scalar"))?;
            out.extend_from_slice(ch.encode_utf8(&mut [0; 4]).as_bytes());
            continue;
        }
        out.push(match x {
            b'n' => 10,
            b't' => 9,
            b'r' => 13,
            b'a' => 7,
            b'b' => 8,
            b'f' => 12,
            b'v' => 11,
            b'\\' | b'?' | b'\'' | b'"' => x,
            b'x' | b'0'..=b'7' => {
                let hex = x == b'x';
                let base = if hex { 16 } else { 8 };
                let mut n = if hex { 0 } else { u32::from(x - b'0') };
                let mut count = 0;
                while let Some(d) = it.peek().and_then(|c| char::from(*c).to_digit(base)) {
                    n = n.saturating_mul(base).saturating_add(d);
                    it.next();
                    count += 1;
                    if !hex && count == 2 {
                        break;
                    }
                }
                if n > 255 || hex && count == 0 {
                    return Err(error(at, "invalid numeric escape"));
                }
                n as u8
            }
            _ => return Err(error(at, "unknown escape")),
        });
    }
    Ok(out)
}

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
mod resource;
impl Preprocessor {
    pub fn new() -> Result<Self> {
        let mut pp = Self::default();
        pp.process("#define __STDC_NO_ATOMICS__ 1\n#define __STDC_NO_THREADS__ 1\n#define __STDC_NO_COMPLEX__ 1\n","<builtins>",0)?;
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
                "__STDC__" | "__LP64__" => Some("1".into()),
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
            let mut replacements = Vec::new();
            if let Some(params) = &def.args {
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
                let selected;
                let body = if def.variadic && def.body.iter().any(|w| w.s == "__VA_OPT__") {
                    selected = resource::optional(
                        &def.body,
                        !self.expand(args.last().unwrap(), blocked)?.is_empty(),
                    )?;
                    &selected
                } else {
                    &def.body
                };
                let param = |w: &Word| params.iter().position(|n| *n == w.s);
                let mut k = 0;
                while let Some(w) = body.get(k) {
                    k += 1;
                    if w.s == "#" {
                        let j = body
                            .get(k)
                            .and_then(param)
                            .ok_or_else(|| error(at, "# requires macro parameter"))?;
                        replacements.push(Word::new(quote(&spelling(&args[j])), at));
                        k += 1;
                    } else if let Some(j) = param(w) {
                        if k > 1 && body[k - 2].s == "##"
                            || body.get(k).is_some_and(|x| x.s == "##")
                        {
                            if args[j].is_empty() {
                                replacements.push(Word::new("", at));
                            } else {
                                replacements.extend_from_slice(&args[j]);
                            }
                        } else {
                            replacements.extend(self.expand(&args[j], blocked)?);
                        }
                    } else {
                        replacements.push(w.to_owned());
                    }
                }
            } else {
                replacements.extend_from_slice(&def.body);
            }
            let mut pasted: Vec<Word> = Vec::new();
            let mut join = false;
            for mut w in replacements {
                w.at = at;
                if w.s == "##" {
                    join = true;
                    continue;
                }
                if join && let Some(last) = pasted.last_mut() {
                    last.s.push_str(&w.s);
                    if !last.s.is_empty() && tokens(&last.s, at)?.len() != 1 {
                        return Err(error(at, "invalid pasted token"));
                    }
                } else {
                    pasted.push(w);
                }
                join = false;
            }
            pasted.retain(|w| !w.s.is_empty());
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
            out.extend(expanded);
            if out.len() > 500_000 {
                return Err(error(at, "macro expansion limit exceeded"));
            }
        }
        Ok(out)
    }
    fn numbers(&mut self, words: &mut [Word]) -> Result<()> {
        for w in words {
            if !w.s.as_bytes().first().is_some_and(u8::is_ascii_digit) {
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
        {
            for w in &mut expanded {
                if w.s == "true" {
                    w.s = "1".into();
                }
            }
        }
        let mut expr = IfExpr(&expanded, 0);
        let v = expr.eval(0, 0)?;
        if expr.1 != expanded.len() {
            return Err(error(expanded[expr.1].at, "invalid #if expression"));
        }
        Ok(v != 0)
    }
    fn defined(&self, n: &str) -> bool {
        self.defs.contains_key(n)
            || matches!(n, "__has_include" | "__has_embed" | "__has_c_attribute")
            || (matches!(n, "__STDC_VERSION__" | "__STDC_HOSTED__"))
            || matches!(
                n,
                "__LP64__" | "__STDC__" | "__FILE__" | "__LINE__" | "__DATE__" | "__TIME__"
            )
    }
    fn flush(&mut self, pending: &mut Vec<Word>, out: &mut Vec<Word>) -> Result<()> {
        if !pending.is_empty() {
            let mut words = self.expand(pending, &mut Vec::new())?;
            self.numbers(&mut words)?;
            out.extend(words);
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
        let mut pos = 0;
        self.line = 0;
        for line in text.split_inclusive('\n') {
            self.line += 1;
            if let Some(s) = line
                .trim_start()
                .strip_prefix('#')
                .or_else(|| line.trim_start().strip_prefix("%:"))
            {
                self.flush(&mut pending, &mut out)?;
                let words = tokens(s, pos)?;
                let Some((first, t)) = words.split_first() else {
                    pos += line.len();
                    continue;
                };
                let arg = t.first().map_or("", |w| w.s.as_str());
                let cmd = first.s.as_str();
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
                        if !ident(arg) {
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
                                let Some(w) = t.get(i).filter(|w| ident(&w.s)) else {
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
                        if t[i..].iter().any(|w| w.s == "__VA_OPT__") {
                            if !variadic {
                                return Err(error(pos, "__VA_OPT__ outside variadic macro"));
                            }
                            resource::optional(&t[i..], false)?;
                        }
                        self.defs.insert(
                            arg.into(),
                            Definition {
                                args,
                                variadic,
                                body: t[i..].to_vec(),
                            },
                        );
                    }
                    "undef" => {
                        self.defs.remove(arg);
                    }
                    "warning" => {
                        self.warnings.push(error(pos, spelling(t)));
                    }
                    "error" => return Err(error(pos, spelling(t))),
                    "pragma" if matches!(arg, "push_macro" | "pop_macro") => {
                        if let Some(w) = t.get(2) {
                            let name = w.s.trim_matches('"');
                            let stack = self.saved.entry(name.into()).or_default();
                            if arg == "push_macro" {
                                stack.push(self.defs.get(name).cloned());
                            } else if let Some(d) = stack.pop() {
                                if let Some(v) = d {
                                    self.defs.insert(name.into(), v);
                                } else {
                                    self.defs.remove(name);
                                }
                            }
                        }
                    }
                    "pragma" => {}
                    "line" => {
                        let t = self.expand(t, &mut Vec::new())?;
                        let arg = t.first().map_or("", |w| &w.s);
                        self.line = arg
                            .parse::<usize>()
                            .map_err(|_| error(pos, "bad #line"))?
                            .saturating_sub(1);
                        if let Some(file) = t.get(1) {
                            self.path = file.s.trim_matches('"').into();
                        }
                    }
                    "embed" => {
                        let spec = self.expand(t, &mut Vec::new())?;
                        self.resource(&spec, pos, Some(&mut out))?;
                    }
                    "include" => {
                        let spec = spelling(&self.expand(t, &mut Vec::new())?);
                        let name = spec.trim_matches(['<', '>', '"']);
                        if !(spec.starts_with('"') && spec.ends_with('"')
                            || spec.starts_with('<') && spec.ends_with('>'))
                            || name.is_empty()
                        {
                            return Err(error(pos, "invalid header name"));
                        }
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
                self.lines.push((pos, self.line));
                let words = tokens(line, pos)?;
                pending.extend(words);
            }
            pos += line.len();
        }
        self.flush(&mut pending, &mut out)?;
        if !levels.is_empty() {
            return Err(error(pos, "missing #endif"));
        }
        self.path = orig;
        self.line = saved;
        Ok(out)
    }
}
struct IfExpr<'a>(&'a [Word], usize);
impl IfExpr<'_> {
    fn eval(&mut self, min: u8, depth: usize) -> Result<i64> {
        if depth > 100 {
            return Err(error(0, "#if nesting too deep"));
        }
        let w = self
            .0
            .get(self.1)
            .ok_or_else(|| error(0, "incomplete #if"))?;
        self.1 += 1;
        let mut a = match w.s.as_str() {
            "(" => {
                let x = self.eval(0, depth + 1)?;
                self.require_token(")")?;
                x
            }
            "-" => self.eval(13, depth + 1)?.wrapping_neg(),
            "+" => self.eval(13, depth + 1)?,
            "!" => i64::from(self.eval(13, depth + 1)? == 0),
            "~" => !self.eval(13, depth + 1)?,
            s if ident(s) => 0,
            s if s.starts_with('\'') => i64::from(decode(s, w.at)?.first().copied().unwrap_or(0)),
            s => number(s).ok_or_else(|| error(w.at, "invalid integer"))? as i64,
        };
        while let Some(op) = self.0.get(self.1) {
            let p = precedence(&op.s);
            if p == 0 || p < min {
                break;
            }
            self.1 += 1;
            if op.s == "?" {
                let yes = self.eval(0, depth + 1)?;
                self.require_token(":")?;
                let no = self.eval(p, depth + 1)?;
                a = if a != 0 { yes } else { no };
                continue;
            }
            let b = self.eval(p + 1, depth + 1)?;
            a = match op.s.as_str() {
                "+" => a.wrapping_add(b),
                "-" => a.wrapping_sub(b),
                "*" => a.wrapping_mul(b),
                "/" => a.checked_div(b).unwrap_or(0),
                "%" => a.checked_rem(b).unwrap_or(0),
                "<<" => a.wrapping_shl(b as u32),
                ">>" => a.wrapping_shr(b as u32),
                "&" => a & b,
                "|" => a | b,
                "^" => a ^ b,
                "&&" => i64::from(a != 0 && b != 0),
                "||" => i64::from(a != 0 || b != 0),
                "==" => i64::from(a == b),
                "!=" => i64::from(a != b),
                "<" => i64::from(a < b),
                ">" => i64::from(a > b),
                "<=" => i64::from(a <= b),
                ">=" => i64::from(a >= b),
                _ => return Err(error(op.at, "bad operator")),
            };
        }
        Ok(a)
    }
    fn require_token(&mut self, s: &str) -> Result<()> {
        if !self.0.get(self.1).is_some_and(|w| w.s == s) {
            return Err(error(0, "incomplete #if"));
        }
        self.1 += 1;
        Ok(())
    }
}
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
pub fn hex_float(s: &str) -> Option<f64> {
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
        return Some(0.0);
    }
    let high = 63 - i64::from(bits.leading_zeros());
    let exponent = power + high;
    if exponent > 1023 {
        return Some(f64::INFINITY);
    }
    if exponent < -1075 {
        return Some(0.0);
    }
    let target = exponent.max(-1022);
    let shift = target - 52 - power;
    let value = if shift > 0 {
        let wide = u128::from(bits);
        let q = (wide >> shift) as u64;
        let half = 1u128 << (shift - 1);
        let tail = wide & ((half << 1) - 1);
        q + u64::from(tail > half || tail == half && (sticky || q & 1 != 0))
    } else {
        bits << (-shift)
    };
    Some(f64::from_bits((((target + 1022) as u64) << 52) + value))
}
