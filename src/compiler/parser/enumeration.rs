use super::*;

impl Compiler {
    // Keep the mathematical value until we know its range. In particular,
    // a high unsigned long long is not a negative signed int, and an
    // implicit increment of ULLONG_MAX must not silently wrap to zero.
    fn fits_enum(&self, t: T, n: i128) -> bool {
        let bits = precision(t).unwrap_or(self.types.size(t) * 8);
        if underlying(t) == BOOL {
            (0..=1).contains(&n)
        } else if self.types.kind(t).unsigned() {
            (0..(1i128 << bits)).contains(&n)
        } else {
            let sign = 1i128 << (bits - 1);
            (-sign..sign).contains(&n)
        }
    }
    fn next_enumerator(&self, t: T, value: i128) -> Result<T> {
        if self.fits_enum(t, value) {
            return Ok(t);
        }
        let bigger = if self.types.kind(t).unsigned() {
            [UINT, ULONG]
        } else {
            [INT, LONG]
        };
        bigger
            .into_iter()
            .find(|&ty| self.fits_enum(ty, value))
            .ok_or_else(|| self.err("enumerator increment overflows"))
    }

    pub(super) fn enumeration(
        &mut self,
        tag: String,
        visible: Option<T>,
        fixed: Option<T>,
        attrs: Attrs,
        at: usize,
    ) -> Result<T> {
        let list = self.eat("{");
        if !list {
            attrs.check(0, self)?;
            if tag.is_empty() {
                return Err(self.err("expected enum tag or definition"));
            }
            if fixed.is_none() {
                let Some(t) = visible else {
                    return Err(self.err("incomplete enumeration"));
                };
                match &self.types[t] {
                    Type::Enumeration { fixed, members, .. } if *fixed || !members.is_empty() => {}
                    Type::Enumeration { .. } => return Err(self.err("incomplete enumeration")),
                    _ => return Err(self.err("conflicting tag kind")),
                }
                if let Some(old) = self.marks.types.get(&t) {
                    self.deprecated(at, &tag, old.deprecated);
                }
                return Ok(t);
            }
            if self.s() != ";" {
                return Err(self.err("enum base requires a definition or standalone declaration"));
            }
        }
        attrs.check(NAMED | NODISCARD, self)?;
        let t = if let Some(&old) = self.scope().tags.get(&tag) {
            let Type::Enumeration { fixed: f, .. } = self.types[old] else {
                return Err(self.err("conflicting tag kind"));
            };
            if f != fixed.is_some() || fixed.is_some_and(|x| x != underlying(old)) {
                return Err(self.err("inconsistent enum underlying type"));
            }
            old
        } else {
            let t = self
                .types
                .enumeration(tag.clone(), fixed.unwrap_or(INT), fixed.is_some());
            if !tag.is_empty() {
                self.scope().tags.insert(tag.clone(), t);
            }
            t
        };
        if !list {
            return Ok(t);
        }
        let attrs = self
            .marks
            .types
            .get(&t)
            .copied()
            .unwrap_or_default()
            .merge(attrs);
        let context = self.marks.deprecated_context;
        self.marks.deprecated_context |= attrs.deprecated != 0;
        let mut members = BTreeMap::new();
        let (mut lo, mut hi) = (0, 0);
        let mut prev = None;
        loop {
            let name = self.id()?;
            let a = self.attributes()?;
            a.check(NAMED, self)?;
            let old = match &self.types[t] {
                Type::Enumeration { members, .. } => members.get(&name).copied(),
                _ => unreachable!(),
            };
            let (n, mut ty) = if self.eat("=") {
                let (n, ty) = self.integer_constant()?;
                let value = if self.types.kind(ty).unsigned() {
                    n as u64 as i128
                } else {
                    n as i128
                };
                (value, if self.fits_enum(INT, value) { INT } else { ty })
            } else if let Some((n, ty)) = prev {
                let value = n + 1;
                (
                    value,
                    if fixed.is_some() {
                        t
                    } else {
                        self.next_enumerator(ty, value)?
                    },
                )
            } else {
                (0, INT)
            };
            if let Some(base) = fixed {
                if !self.fits_enum(base, n) {
                    return Err(self.err("enumerator outside underlying type"));
                }
                ty = t;
            }
            if members.insert(name.clone(), n as i64).is_some() {
                return Err(self.err("duplicate enumerator"));
            }
            if let Some(value) = old {
                let Some(symbol) = self.scope().names.get(&name) else {
                    return Err(self.err("missing enumerator"));
                };
                ty = symbol.ty;
                if value != n as i64 || !self.fits_enum(ty, n) {
                    return Err(self.err("conflicting enumerator value"));
                }
            } else {
                self.bind(
                    name.clone(),
                    Symbol {
                        register: false,
                        ty,
                        loc: Loc::Constant(n as i64),
                        qualifiers: Qualifiers::NONE,
                    },
                )?;
            }
            self.mark_name(
                &name,
                if a.deprecated != 0 {
                    a.deprecated
                } else {
                    attrs.deprecated
                },
            );
            lo = lo.min(n);
            hi = hi.max(n);
            prev = Some((n, ty));
            if !self.eat(",") || self.s() == "}" {
                break;
            }
        }
        self.need("}")?;
        self.marks.deprecated_context = context;
        let base = if let Some(base) = fixed {
            base
        } else if lo < 0 {
            if !self.fits_enum(LONG, hi) {
                return Err(self.err("no integer type represents all enumerators"));
            }
            if self.fits_enum(INT, lo) && self.fits_enum(INT, hi) {
                INT
            } else {
                LONG
            }
        } else if self.fits_enum(UINT, hi) {
            UINT
        } else {
            ULONG
        };
        if let Type::Enumeration { members: old, .. } = &self.types[t]
            && !old.is_empty()
            && *old != members
        {
            return Err(self.err("conflicting enumeration definition"));
        }
        let int_members = fixed.is_none() && self.fits_enum(INT, lo) && self.fits_enum(INT, hi);
        let ty = self.types.finish_enum(t, base, members);
        let Type::Enumeration { members, .. } = &self.types[ty] else {
            unreachable!()
        };
        let scope = self.scopes.last_mut().unwrap_or(&mut self.statics);
        for name in members.keys() {
            scope.names.get_mut(name).unwrap().ty = if int_members { INT } else { ty };
        }
        if !tag.is_empty() {
            scope.tags.insert(tag, ty);
        }
        if attrs.deprecated != 0 || attrs.nodiscard != 0 {
            self.marks.types.insert(ty, attrs);
        }
        Ok(ty)
    }
}
