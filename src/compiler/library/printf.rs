//! Specialize an unambiguous literal format shared by every printf call.
//! Only instruction choices and numeric offsets are embedded in the C
//! implementation. The caller's text stays in its original string object.
use super::Word;
use alloc::string::String;
use core::fmt::Write;

pub(super) fn plain(tokens: &[Word]) -> Option<&str> {
    let [open, fmt, after, ..] = tokens else {
        return None;
    };
    if open.s != "(" || !matches!(after.s.as_str(), "," | ")") {
        return None;
    }
    let text = fmt.s.strip_prefix('"')?.strip_suffix('"')?;
    let mut chars = text.bytes().peekable();
    while let Some(b) = chars.next() {
        match b {
            b'\\' => match chars.next()? {
                b'n' | b't' | b'r' | b'\\' | b'"' => {}
                _ => return None,
            },
            b'%' => {
                let wide = chars.next_if_eq(&b'l').is_some();
                if wide {
                    chars.next_if_eq(&b'l');
                }
                match chars.next()? {
                    b'i' | b'd' | b'u' | b'b' | b'B' | b'x' | b'X' | b'o' => {}
                    b'%' | b's' | b'c' if !wide => {}
                    _ => return None,
                }
            }
            _ => {}
        }
    }
    Some(text)
}

fn span(code: &mut String, start: usize, n: usize) {
    if n != 0 {
        write!(
            code,
            "if(__rcc_output(&__out,fmt+{start},{n})!={n})return -1;n+={n};"
        )
        .unwrap();
    }
}

// The format has already been validated by plain(). Long, repetitive
// formats are cheaper to parse with the shared formatter at runtime.
pub(super) fn specialize(text: &str, budget: usize) -> Option<String> {
    let mut code = String::from(
        "int printf(const char *fmt,...){va_list args=__rcc_va();int n=0;char buf[65],*s;long v;unsigned long u,k;",
    );
    let mut chars = text.bytes().peekable();
    let (mut start, mut offset) = (0, 0);
    while let Some(c) = chars.next() {
        if c != b'%' {
            if c == b'\\' {
                chars.next()?;
            }
            offset += 1;
            continue;
        }
        if chars.next_if_eq(&b'%').is_some() {
            span(&mut code, start, offset + 1 - start);
            if code.len() >= budget {
                return None;
            }
            offset += 2;
            start = offset;
            continue;
        }
        span(&mut code, start, offset - start);
        let wide = chars.next_if_eq(&b'l').is_some();
        if wide {
            offset += 1 + usize::from(chars.next_if_eq(&b'l').is_some());
        }
        offset += 2;
        start = offset;
        let spec = chars.next()?;
        match spec {
            b's' => code.push_str("s=*(char**)args;k=strlen(s);"),
            b'c' => code.push_str("s=buf;*s=*(int*)args;k=1;"),
            _ => {
                let signed = matches!(spec, b'i' | b'd');
                let ty = if wide { "long" } else { "int" };
                if signed {
                    write!(
                        code,
                        "v=*({ty}*)args;u=v<0?0UL-(unsigned long)v:(unsigned long)v;"
                    )
                    .unwrap();
                } else {
                    write!(code, "u=*(unsigned {ty}*)args;").unwrap();
                }
                let base = match spec {
                    b'b' | b'B' => 2,
                    b'o' => 8,
                    b'x' | b'X' => 16,
                    _ => 10,
                };
                let digit = match spec {
                    b'X' => "\"0123456789ABCDEF\"[u%16]",
                    b'x' => "\"0123456789abcdef\"[u%16]",
                    _ => "",
                };
                code.push_str("s=buf+65;do{*--s=");
                if digit.is_empty() {
                    write!(code, "'0'+u%{base}").unwrap();
                } else {
                    code.push_str(digit);
                }
                write!(code, ";u/={base};}}while(u);").unwrap();
                if signed {
                    code.push_str("if(v<0)*--s='-';");
                }
                code.push_str("k=buf+65-s;");
            }
        }
        code.push_str("if(__rcc_output(&__out,s,k)!=k)return -1;n+=k;args-=8;");
        if code.len() >= budget {
            return None;
        }
    }
    span(&mut code, start, offset - start);
    code.push_str("return n;}");
    (code.len() < budget).then_some(code)
}
