//! Balanced token groups shared by optional macro arguments and resource queries.
use super::*;

fn group<'a>(t: &'a [Word], i: &mut usize, at: usize) -> Result<&'a [Word]> {
    if !t.get(*i).is_some_and(|w| w.s == "(") {
        return Err(error(at, "expected '('"));
    }
    *i += 1;
    let start = *i;
    let mut depth = 0;
    while let Some(w) = t.get(*i) {
        *i += 1;
        match w.s.as_str() {
            "(" => depth += 1,
            ")" if depth == 0 => return Ok(&t[start..*i - 1]),
            ")" => depth -= 1,
            _ => {}
        }
    }
    Err(error(at, "unterminated token group"))
}
pub(super) fn optional(t: &[Word], present: bool) -> Result<Vec<Word>> {
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(w) = t.get(i) {
        i += 1;
        if w.s != "__VA_OPT__" {
            out.push(w.clone());
            continue;
        }
        let part = group(t, &mut i, w.at)?;
        if part.iter().any(|x| x.s == "__VA_OPT__") {
            return Err(error(w.at, "nested __VA_OPT__"));
        }
        if present {
            out.extend_from_slice(part);
        } else if out.last().is_some_and(|x| x.s == "##") || t.get(i).is_some_and(|x| x.s == "##") {
            out.push(Word::new("", w.at));
        }
    }
    Ok(out)
}
impl Preprocessor {
    // Quoted names start relative to the including source. Both targets
    // search explicit include directories before the built-in headers.
    pub(super) fn external(
        &self,
        name: &str,
        local: bool,
        limit: usize,
        at: usize,
    ) -> Result<Option<(String, Vec<u8>)>> {
        let relative = self.path.rsplit_once('/').map_or("", |(dir, _)| dir);
        let dirs = local
            .then_some(relative)
            .into_iter()
            .chain(self.includes.iter().map(String::as_str));
        for dir in dirs {
            let path = if name.starts_with('/') || dir.is_empty() {
                name.into()
            } else {
                format!("{dir}/{name}")
            };
            #[cfg(target_os = "none")]
            {
                let _ = at;
                if let Some(read) = self.reader
                    && let Some(bytes) = read(&path, limit)
                {
                    return Ok(Some((path, bytes)));
                }
            }
            #[cfg(not(target_os = "none"))]
            if std::path::Path::new(&path).is_file() {
                use std::io::Read;
                let mut bytes = Vec::new();
                std::fs::File::open(&path)
                    .and_then(|f| f.take(limit as u64).read_to_end(&mut bytes))
                    .map_err(|e| error(at, e.to_string()))?;
                return Ok(Some((path, bytes)));
            }
        }
        Ok(None)
    }
    pub(super) fn probes(&self, t: Vec<Word>) -> Result<Vec<Word>> {
        let mut i = 0;
        let mut out = Vec::new();
        while let Some(w) = t.get(i) {
            i += 1;
            let n = match w.s.as_str() {
                "__has_c_attribute" => match spelling(group(&t, &mut i, w.at)?).trim_matches('_') {
                    "deprecated" | "fallthrough" | "maybe_unused" => 201904,
                    "nodiscard" => 202003,
                    "noreturn" => 202202,
                    "unsequenced" | "reproducible" => 202207,
                    _ => 0,
                },
                "__has_include" => {
                    let spec = spelling(group(&t, &mut i, w.at)?);
                    let name = spec.trim_matches(['<', '>', '"']);
                    let external = self
                        .external(name, spec.starts_with('"'), 0, w.at)?
                        .is_some();
                    i32::from(external || super::super::library::header(name).is_some())
                }
                "__has_embed" => self.resource(group(&t, &mut i, w.at)?, w.at, None)?,
                _ => {
                    out.push(w.clone());
                    continue;
                }
            };
            out.push(Word::new(n.to_string(), w.at));
        }
        Ok(out)
    }
    pub(super) fn resource(
        &self,
        t: &[Word],
        at: usize,
        out: Option<&mut Vec<Word>>,
    ) -> Result<i32> {
        let local = t.first().is_some_and(|w| w.s.starts_with('"'));
        let mut i = if local {
            1
        } else if t.first().is_some_and(|w| w.s == "<") {
            t.iter()
                .position(|w| w.s == ">")
                .ok_or_else(|| error(at, "missing '>'"))?
                + 1
        } else {
            return Err(error(at, "missing resource name"));
        };
        let spec = spelling(&t[..i]);
        let name = spec.trim_matches(['<', '>', '"']);
        let mut params = BTreeMap::new();
        while let Some(w) = t.get(i) {
            i += 1;
            let key = w.s.trim_matches('_');
            if !matches!(key, "limit" | "prefix" | "suffix" | "if_empty") {
                if out.is_none() {
                    return Ok(0);
                }
                return Err(error(at, "unsupported embed parameter"));
            }
            if params.insert(key, group(t, &mut i, at)?).is_some() {
                return Err(error(at, "duplicate embed parameter"));
            }
        }
        let limit = if let Some(v) = params.get("limit") {
            let mut expr = IfExpr(v, 0);
            let n = expr.eval(0, 0)?;
            if n < 0 || expr.1 != v.len() {
                return Err(error(at, "invalid embed limit"));
            }
            n as usize
        } else {
            usize::MAX
        };
        let external = self.external(
            name,
            local,
            if out.is_some() { limit } else { limit.min(1) },
            at,
        )?;
        let input = external
            .as_ref()
            .map(|(_, data)| data.as_slice())
            .or_else(|| super::super::library::header(name).map(str::as_bytes));
        let Some(bytes) = input else {
            if out.is_none() {
                return Ok(0);
            }
            return Err(error(at, format!("resource not found: {name}")));
        };
        let bytes = &bytes[..limit.min(bytes.len())];
        if let Some(out) = out {
            let param = |s: &str| params.get(s).copied().unwrap_or_default();
            if bytes.is_empty() {
                out.extend_from_slice(param("if_empty"));
            } else {
                out.extend_from_slice(param("prefix"));
                for (j, b) in bytes.iter().enumerate() {
                    if j != 0 {
                        out.push(Word::new(",", at));
                    }
                    out.push(Word::new(b.to_string(), at));
                }
                out.extend_from_slice(param("suffix"));
            }
        }
        Ok(if bytes.is_empty() { 2 } else { 1 })
    }
}
