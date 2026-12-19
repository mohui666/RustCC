//! Replacement-list operators apply only to tokens from the definition.
//! Preserve empty arguments until all surrounding pastes have been performed.
use super::*;

fn validate(
    body: &[Word],
    params: Option<&[Spelling]>,
    variadic: bool,
    nested: bool,
) -> Result<()> {
    if let Some(w) = body
        .first()
        .filter(|w| w.s == "##")
        .or_else(|| body.last().filter(|w| w.s == "##"))
    {
        return Err(error(w.at, "## at edge of replacement list"));
    }
    let mut i = 0;
    while let Some(w) = body.get(i) {
        i += 1;
        match w.s.as_str() {
            "#" if let Some(names) = params => {
                if !body
                    .get(i)
                    .is_some_and(|n| names.contains(&n.s) || n.s == "__VA_OPT__")
                {
                    return Err(error(w.at, "# requires macro parameter"));
                }
            }
            "__VA_ARGS__" if !variadic => {
                return Err(error(w.at, "__VA_ARGS__ outside variadic macro"));
            }
            "__VA_OPT__" => {
                if !variadic {
                    return Err(error(w.at, "__VA_OPT__ outside variadic macro"));
                }
                if nested {
                    return Err(error(w.at, "nested __VA_OPT__"));
                }
                validate(resource::group(body, &mut i, w.at)?, params, variadic, true)?;
            }
            _ => {}
        }
    }
    Ok(())
}

impl Preprocessor {
    pub(super) fn define(&mut self, name: &str, at: usize, def: Definition) -> Result<()> {
        validate(&def.body, def.args.as_deref(), def.variadic, false)?;
        if let Some(prev) = self.defs.get(name) {
            if prev != &def {
                return Err(error(at, format!("incompatible redefinition of {name}")));
            }
        } else {
            self.changes.push((name.into(), None));
            self.defs.insert(name.into(), def);
        }
        Ok(())
    }
}

// A scan owns the tokens still to visit in reverse order. Replacement
// tokens share the same input as the rest of the file. A function-like
// invocation may therefore cross any number of replacement boundaries.
#[derive(Default)]
struct Scan<'a> {
    input: Vec<Word>,
    out: Vec<Word>,
    end: Vec<(usize, &'a str)>,
}

impl<'a> Scan<'a> {
    fn new(mut input: Vec<Word>) -> Self {
        input.reverse();
        Self {
            out: Vec::with_capacity(input.len()),
            input,
            ..Self::default()
        }
    }
    fn finish(&mut self, active: &mut alloc::collections::BTreeSet<&'a str>, remaining: usize) {
        while self.end.last().is_some_and(|&(n, _)| n >= remaining) {
            active.remove(self.end.pop().unwrap().1);
        }
    }
    fn arguments(&mut self, def: &Definition, at: usize) -> Result<Vec<Vec<Word>>> {
        let params = def.args.as_ref().unwrap();
        self.input.pop(); // opening parenthesis
        let mut args = vec![Vec::new()];
        let mut depth = 0;
        loop {
            let w = self
                .input
                .pop()
                .ok_or_else(|| error(at, "unterminated macro invocation"))?;
            match w.s.as_str() {
                ")" if depth == 0 => break,
                "(" => depth += 1,
                ")" => depth -= 1,
                "," if depth == 0 && (!def.variadic || args.len() < params.len()) => {
                    args.push(Vec::new());
                    continue;
                }
                _ => {}
            }
            args.last_mut().unwrap().push(w);
        }
        if params.is_empty() && args.len() == 1 && args[0].is_empty() {
            args.clear();
        }
        if def.variadic && args.len() + 1 == params.len() {
            args.push(Vec::new());
        }
        if args.len() != params.len() {
            return Err(error(at, "macro argument count mismatch"));
        }
        Ok(args)
    }
    fn rescan(
        &mut self,
        active: &mut alloc::collections::BTreeSet<&'a str>,
        name: &'a str,
        mut words: Vec<Word>,
        space: bool,
    ) {
        if let Some(first) = words.first_mut() {
            first.space = space;
            active.insert(name);
            self.end.push((self.input.len(), name));
            self.input.extend(words.into_iter().rev());
        }
    }
}

struct Call<'a> {
    name: &'a str,
    def: &'a Definition,
    raw: Vec<Vec<Word>>,
    expanded: Vec<Option<Vec<Word>>>,
    at: usize,
    space: bool,
    cursor: usize,
}

impl Call<'_> {
    // Expand parameters at their first ordinary use. An argument used
    // only with # or ##, or in an omitted __VA_OPT__, stays unexpanded.
    fn next_argument(&mut self) -> Result<Option<(usize, Vec<Word>)>> {
        let Some(params) = &self.def.args else {
            return Ok(None);
        };
        let body = &self.def.body;
        while let Some(w) = body.get(self.cursor) {
            let i = self.cursor;
            self.cursor += 1;
            let slot = if w.s == "__VA_OPT__" {
                let var = self.raw.len() - 1;
                if let Some(words) = &self.expanded[var] {
                    if words.is_empty() {
                        resource::group(body, &mut self.cursor, w.at)?;
                    }
                    continue;
                }
                self.cursor = i;
                var
            } else {
                if (i != 0 && matches!(body[i - 1].s.as_str(), "#" | "##"))
                    || body.get(i + 1).is_some_and(|t| t.s == "##")
                {
                    continue;
                }
                let Some(j) = params.iter().position(|p| p == &w.s) else {
                    continue;
                };
                j
            };
            if self.expanded[slot].is_some() {
                continue;
            }
            // With no stringizing or pasting, transfer the original
            // tokens directly into the argument's independent rescan.
            let words = if body.iter().any(|w| matches!(w.s.as_str(), "#" | "##")) {
                self.raw[slot].clone()
            } else {
                core::mem::take(&mut self.raw[slot])
            };
            if words.is_empty() {
                self.expanded[slot] = Some(words);
                continue;
            }
            return Ok(Some((slot, words)));
        }
        Ok(None)
    }
    fn argument(&self, i: usize) -> &[Word] {
        self.expanded[i]
            .as_deref()
            .expect("ordinary macro argument was expanded")
    }
    fn list(&self, body: &[Word]) -> Result<Vec<Word>> {
        let mut out: Vec<Word> = Vec::new();
        let mut i = 0;
        let mut paste = false;
        while let Some(first) = body.get(i) {
            i += 1;
            if first.s == "##" {
                paste = true;
                continue;
            }
            let stringize = first.s == "#" && self.def.args.is_some();
            let w = if stringize {
                i += 1;
                &body[i - 1] // validated at definition
            } else {
                first
            };
            let mut items = if w.s == "__VA_OPT__" {
                let inner = resource::group(body, &mut i, w.at)?;
                if self.argument(self.raw.len() - 1).is_empty() {
                    Vec::new()
                } else {
                    self.list(inner)?
                }
            } else if let Some(j) = self
                .def
                .args
                .as_ref()
                .and_then(|a| a.iter().position(|p| *p == w.s))
            {
                if stringize || paste || body.get(i).is_some_and(|w| w.s == "##") {
                    self.raw[j].clone()
                } else {
                    self.argument(j).to_vec()
                }
            } else {
                vec![w.clone()]
            };
            if stringize {
                items.retain(|w| !w.s.is_empty());
                items = vec![Word::new(super::stringize(&items), self.at)];
            } else if items.is_empty() {
                items.push(Word::new("", self.at));
            }
            items[0].space = first.space;
            for item in &mut items {
                item.at = self.at;
            }
            let mut items = items.into_iter();
            if paste {
                let left = out
                    .last_mut()
                    .ok_or_else(|| error(self.at, "missing paste operand"))?;
                let right = items.next().unwrap();
                if left.s.is_empty() {
                    *left = right;
                } else if !right.s.is_empty() {
                    let text = format!("{}{}", left.s.original(), right.s.original());
                    let mut joined = tokens(&text, self.at)?;
                    if joined.len() != 1 {
                        return Err(error(self.at, "invalid pasted token"));
                    }
                    left.s = joined.pop().unwrap().s;
                    left.hidden = false;
                }
                paste = false;
            }
            out.extend(items);
        }
        Ok(out)
    }
}

impl Preprocessor {
    pub(super) fn expand(&self, input: Vec<Word>) -> Result<Vec<Word>> {
        let mut active = alloc::collections::BTreeSet::new();
        let mut scan = Scan::new(input);
        // An argument is expanded in isolation, before the outer macro
        // becomes disabled. Suspended calls live on the heap.
        let mut parents: Vec<(Scan<'_>, Call<'_>, usize)> = Vec::new();
        loop {
            scan.finish(&mut active, scan.input.len());
            let mut call = if let Some(mut word) = scan.input.pop() {
                let at = word.at;
                let name = word.s.as_str();
                if name
                    .as_bytes()
                    .first()
                    .is_none_or(|&b| b.is_ascii() && b != b'_' && !b.is_ascii_alphabetic())
                {
                    scan.out.push(word);
                    continue;
                }
                if matches!(name, "__has_include" | "__has_embed")
                    && scan.input.last().is_some_and(|w| w.s == "(")
                    && scan.input.iter().rev().nth(1).is_some_and(|w| w.s == "<")
                    && let Some(end) = scan.input.iter().rposition(|w| w.s == ">")
                {
                    scan.out.push(word);
                    scan.out.extend(scan.input.drain(end..).rev());
                    continue;
                }
                let builtin = match name {
                    "__LINE__" => Some(
                        self.lines
                            .partition_point(|p| p.0 <= at)
                            .checked_sub(1)
                            .map_or(self.line, |i| self.lines[i].1)
                            .to_string(),
                    ),
                    "__FILE__" => Some(self.file_literal.clone()),
                    "__STDC_EMBED_NOT_FOUND__" => Some("0".into()),
                    "__STDC_EMBED_FOUND__" => Some("1".into()),
                    "__STDC_EMBED_EMPTY__" => Some("2".into()),
                    "__STDC_VERSION__" => Some(crate::VERSION.into()),
                    "__STDC_HOSTED__" => Some("1".into()),
                    "__STDC__" | "__LP64__" | "__STDC_UTF_16__" | "__STDC_UTF_32__" => {
                        Some("1".into())
                    }
                    "__DATE__" => Some(self.stamp(true)),
                    "__TIME__" => Some(self.stamp(false)),
                    _ => None,
                };
                if let Some(value) = builtin {
                    word.s = value.into();
                    scan.out.push(word);
                    continue;
                }
                let Some((key, def)) = self.defs.get_key_value(name) else {
                    scan.out.push(word);
                    continue;
                };
                if word.hidden || active.contains(name) {
                    // A suppressed occurrence stays unavailable even if
                    // a subsequent substitution examines it again.
                    word.hidden = true;
                    scan.out.push(word);
                    continue;
                }
                let raw = if def.args.is_some() {
                    if !scan.input.last().is_some_and(|w| w.s == "(") {
                        scan.out.push(word);
                        continue;
                    }
                    let args = scan.arguments(def, at)?;
                    // The closing parenthesis still belongs to every
                    // replacement ending at that token. Keep those names
                    // disabled during argument expansion AND rescan.
                    scan.finish(&mut active, scan.input.len() + 1);
                    args
                } else {
                    if !def.body.iter().any(|w| w.s == "##") {
                        let mut words = def.body.clone();
                        for w in &mut words {
                            w.at = at;
                        }
                        scan.rescan(&mut active, key, words, word.space);
                        continue;
                    }
                    Vec::new()
                };
                Call {
                    name: key,
                    def,
                    expanded: vec![None; raw.len()],
                    raw,
                    at,
                    space: word.space,
                    cursor: 0,
                }
            } else if let Some((outer, mut call, slot)) = parents.pop() {
                call.expanded[slot] = Some(scan.out);
                scan = outer;
                call
            } else {
                return Ok(scan.out);
            };
            if let Some((slot, arg)) = call.next_argument()? {
                // In nested f(f(...)) calls most input tokens move to the
                // inner scan. Do not retain a quadratic sum of spare buffers.
                if scan.input.capacity() > 64 && scan.input.len() < scan.input.capacity() / 4 {
                    scan.input.shrink_to(8);
                }
                parents.push((scan, call, slot));
                scan = Scan::new(arg);
            } else {
                let mut words = call.list(&call.def.body)?;
                words.retain(|w| !w.s.is_empty());
                scan.rescan(&mut active, call.name, words, call.space);
            }
        }
    }
}
