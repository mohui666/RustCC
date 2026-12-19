//! Balanced token groups shared by optional macro arguments and resource queries.
use super::*;

pub(super) fn group<'a>(t: &'a [Word], i: &mut usize, at: usize) -> Result<&'a [Word]> {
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
// Macro argument lists balance parentheses alone. An embed parameter
// must also balance nested brackets and braces without crossing pairs.
fn parameter<'a>(t: &'a [Word], i: &mut usize, at: usize) -> Result<&'a [Word]> {
    let words = group(t, i, at)?;
    let mut closing = Vec::new();
    for w in words {
        match w.s.as_str() {
            "(" => closing.push(")"),
            "[" => closing.push("]"),
            "{" => closing.push("}"),
            ")" | "]" | "}" if closing.pop() != Some(w.s.as_str()) => {
                return Err(error(w.at, "unbalanced embed parameter"));
            }
            _ => {}
        }
    }
    if !closing.is_empty() {
        return Err(error(at, "unbalanced embed parameter"));
    }
    Ok(words)
}

impl Preprocessor {
    // A literal angle-bracket header name is one preprocessing token.
    // Only a computed name and any trailing embed arguments expand macros.
    pub(super) fn resource_tokens(&self, t: &[Word]) -> Result<Vec<Word>> {
        let len = if t.first().is_some_and(|w| w.s == "<") {
            t.iter().position(|w| w.s == ">").map_or(t.len(), |i| i + 1)
        } else {
            0
        };
        let mut words = t[..len].to_vec();
        words.extend(self.expand(t[len..].to_vec())?);
        Ok(words)
    }
    // Quoted names start relative to the including source. Both targets
    // search explicit include directories before the built-in headers.
    pub(super) fn external(
        &self,
        name: &str,
        local: bool,
        limit: usize,
        at: usize,
    ) -> Result<Option<(String, Vec<u8>)>> {
        #[cfg(target_os = "none")]
        let relative = self.file.rsplit_once('/').map_or("", |(dir, _)| dir);
        #[cfg(not(target_os = "none"))]
        let relative = std::path::Path::new(&self.file)
            .parent()
            .and_then(std::path::Path::to_str)
            .unwrap_or_default();
        let dirs = local
            .then_some(relative)
            .into_iter()
            .chain(self.includes.iter().map(String::as_str));
        for dir in dirs {
            #[cfg(not(target_os = "none"))]
            let path = std::path::Path::new(dir)
                .join(name)
                .to_string_lossy()
                .into_owned();
            #[cfg(target_os = "none")]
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
                "__has_c_attribute" => {
                    let attr = group(&t, &mut i, w.at)?;
                    let available = match attr {
                        [name] if token_name(&name.s) => {
                            crate::standard::standard_attribute(&name.s)
                        }
                        [ns, a, b, name]
                            if token_name(&ns.s)
                                && a.s == ":"
                                && b.s == ":"
                                && token_name(&name.s) =>
                        {
                            false
                        }
                        _ => return Err(error(w.at, "invalid attribute probe")),
                    };
                    out.push(Word::new(
                        if available { crate::VERSION } else { "0" },
                        w.at,
                    ));
                    continue;
                }
                "__has_include" => {
                    let spec = spelling(group(&t, &mut i, w.at)?);
                    let name = header_name(&spec, w.at)?;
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
        let name = header_name(&spec, at)?;
        let mut params = BTreeMap::new();
        let mut supported = true;
        while let Some(w) = t.get(i) {
            i += 1;
            if !token_name(&w.s) {
                return Err(error(w.at, "expected embed parameter name"));
            }
            if t.get(i).is_some_and(|x| x.s == ":") {
                if !t.get(i + 1).is_some_and(|x| x.s == ":")
                    || !t.get(i + 2).is_some_and(|x| token_name(&x.s))
                {
                    return Err(error(w.at, "invalid prefixed embed parameter"));
                }
                i += 3;
                if t.get(i).is_some_and(|x| x.s == "(") {
                    parameter(t, &mut i, w.at)?;
                }
                if out.is_some() {
                    return Err(error(w.at, "unsupported embed parameter"));
                }
                // Even with an unsupported vendor parameter, validate the
                // rest of the query before reporting NOT_FOUND.
                supported = false;
                continue;
            }
            let key =
                w.s.strip_prefix("__")
                    .and_then(|s| s.strip_suffix("__"))
                    .unwrap_or(&w.s);
            if !matches!(key, "limit" | "prefix" | "suffix" | "if_empty") {
                return Err(error(w.at, "unsupported embed parameter"));
            }
            let words = parameter(t, &mut i, w.at)?;
            validate_plain_tokens(words)?;
            if params.insert(key, words).is_some() {
                return Err(error(w.at, "duplicate embed parameter"));
            }
        }
        let limit = if let Some(v) = params.get("limit") {
            if let Some(w) = v.iter().find(|w| w.s == "defined") {
                return Err(error(w.at, "defined in embed limit"));
            }
            let mut expanded = self.probes(v.to_vec())?;
            Self::numbers(&mut expanded)?;
            let n = condition::evaluate(&expanded)?;
            if !n.unsigned && n.bits > i64::MAX as u64 {
                return Err(error(at, "invalid embed limit"));
            }
            n.bits as usize
        } else {
            usize::MAX
        };
        if !supported {
            return Ok(0);
        }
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
