//! Replacement-list operators apply only to tokens from the definition.
//! Preserve empty arguments until all surrounding pastes have been performed.
use super::*;

fn validate(body: &[Word], params: Option<&[String]>, variadic: bool, nested: bool) -> Result<()> {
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
            let same = def.args == prev.args
                && def.variadic == prev.variadic
                && def.body.len() == prev.body.len()
                && def
                    .body
                    .iter()
                    .zip(&prev.body)
                    .enumerate()
                    .all(|(i, (a, b))| a.s == b.s && (i == 0 || a.space == b.space));
            if !same {
                return Err(error(at, format!("incompatible redefinition of {name}")));
            }
        } else {
            self.defs.insert(name.into(), def);
        }
        Ok(())
    }
    pub(super) fn replace(
        &self,
        def: &Definition,
        raw: Vec<Vec<Word>>,
        blocked: &mut Vec<String>,
        at: usize,
    ) -> Result<Vec<Word>> {
        let mut call = Call {
            pp: self,
            def,
            expanded: vec![None; raw.len()],
            raw,
            at,
            blocked,
        };
        let mut result = call.list(&def.body)?;
        result.retain(|w| !w.s.is_empty());
        Ok(result)
    }
}

struct Call<'a> {
    pp: &'a Preprocessor,
    def: &'a Definition,
    raw: Vec<Vec<Word>>,
    expanded: Vec<Option<Vec<Word>>>,
    blocked: &'a mut Vec<String>,
    at: usize,
}
impl Call<'_> {
    fn argument(&mut self, i: usize) -> Result<&[Word]> {
        if self.expanded[i].is_none() {
            self.expanded[i] = Some(self.pp.expand(&self.raw[i], self.blocked)?);
        }
        Ok(self.expanded[i].as_ref().unwrap())
    }
    fn list(&mut self, body: &[Word]) -> Result<Vec<Word>> {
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
                if self.argument(self.raw.len() - 1)?.is_empty() {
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
                    self.argument(j)?.to_vec()
                }
            } else {
                vec![w.clone()]
            };
            if stringize {
                items.retain(|w| !w.s.is_empty());
                items = vec![Word::new(quote(&spelling(&items)), self.at)];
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
                    left.s = right.s;
                } else if !right.s.is_empty() {
                    left.s.push_str(&right.s);
                    let mut joined = tokens(&left.s, self.at)?;
                    if joined.len() != 1 {
                        return Err(error(self.at, "invalid pasted token"));
                    }
                    left.s = joined.pop().unwrap().s;
                }
                paste = false;
            }
            out.extend(items);
        }
        Ok(out)
    }
}
