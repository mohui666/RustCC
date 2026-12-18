use super::*;
impl Compiler {
    // A variably modified declaration introduces a lifetime even if it
    // only defines a typedef or a pointer. Fallthrough releases the oldest
    // live allocation in this scope, which also discards all newer ones.
    pub(super) fn close_variable_scope(&mut self) {
        let depth = self.scopes.len();
        let mut release = None;
        for scope in &mut self.variable_scopes {
            if scope.depth == depth && scope.end == usize::MAX {
                scope.end = self.f.ops.len();
                release = release.or(scope.allocation);
            }
        }
        if let Some(slot) = release {
            self.emit(StackFree(slot));
        }
    }
    pub(super) fn resolve_variable_scopes(&mut self) -> Result<()> {
        if self.variable_scopes.is_empty() {
            return Ok(());
        }
        let mut positions = alloc::vec![0;self.f.labels];
        for (i, op) in self.f.ops.iter().enumerate() {
            if let Label(l) = *op {
                positions[l] = i;
            }
        }
        let scopes = core::mem::take(&mut self.variable_scopes);
        let ops = core::mem::take(&mut self.f.ops);
        self.f.ops.reserve(ops.len());
        for (i, op) in ops.into_iter().enumerate() {
            if let Jump(l) | Jz(l) = op {
                let mut release = None;
                for scope in &scopes {
                    let span = scope.start..scope.end;
                    match (span.contains(&i), span.contains(&positions[l])) {
                        (false, true) => {
                            return Err(
                                self.err("jump into scope of variably modified declaration")
                            );
                        }
                        (true, false) => release = release.or(scope.allocation),
                        _ => {}
                    }
                }
                if let Some(slot) = release {
                    if matches!(op, Jz(_)) {
                        let free = self.label();
                        let skip = self.label();
                        self.f.ops.extend([
                            Jz(free),
                            Jump(skip),
                            Label(free),
                            StackFree(slot),
                            Jump(l),
                            Label(skip),
                        ]);
                        continue;
                    }
                    self.emit(StackFree(slot));
                }
            }
            self.emit(op);
        }
        Ok(())
    }
    pub(super) fn block(&mut self) -> Result<()> {
        while !self.eat("}") {
            if self.s().is_empty() {
                return Err(self.err("unterminated block"));
            }
            let attrs = self.attributes()?;
            if self.is_type() && self.next() != ":" {
                self.finish_fallthrough(false)?;
                self.declare_with(false, attrs)?;
            } else {
                self.statement_with(attrs, true)?;
            }
        }
        Ok(())
    }
    fn discard(&mut self, end: &str) -> Result<()> {
        if !self.eat(end) {
            let e = self.expr(0)?;
            self.discard_value(e)?;
            self.need(end)?;
        }
        Ok(())
    }
    fn condition(&mut self) -> Result<()> {
        self.need("(")?;
        let e = self.expr(0)?;
        self.truth(e)?;
        self.need(")")
    }
    fn statement(&mut self) -> Result<()> {
        let attrs = self.attributes()?;
        self.statement_with(attrs, false)
    }
    fn finish_fallthrough(&mut self, case: bool) -> Result<()> {
        if let Some(sw) = self.switches.last_mut()
            && core::mem::take(&mut sw.fallthrough)
            && !case
        {
            return Err(self.err(
                "fallthrough must lead to a case or default label in the same switch and iteration",
            ));
        }
        Ok(())
    }
    fn statement_with(&mut self, attrs: Attrs, block_item: bool) -> Result<()> {
        let case = matches!(self.s(), "case" | "default");
        self.finish_fallthrough(case)?;
        if attrs.has(FALLTHROUGH) {
            attrs.check(FALLTHROUGH, self)?;
            if !block_item || !self.eat(";") {
                return Err(self.err("invalid placement of fallthrough"));
            }
            let Some(sw) = self.switches.last_mut() else {
                return Err(self.err("fallthrough outside switch"));
            };
            sw.fallthrough = true;
            return Ok(());
        }
        let label = case || pp::ident(self.s()) && self.next() == ":";
        attrs.check(if label { UNUSED } else { 0 }, self)?;
        self.enter()?;
        self.inner(block_item)?;
        self.depth -= 1;
        Ok(())
    }
    fn named(&mut self, name: String, define: bool) -> Result<usize> {
        if let Some((id, set)) = self.labels.get_mut(&name) {
            if define && *set {
                return Err(self.err("duplicate label"));
            }
            *set |= define;
            return Ok(*id);
        }
        let id = self.label();
        self.labels.insert(name, (id, define));
        Ok(id)
    }
    fn loop_body(&mut self, done: usize, step: usize) -> Result<()> {
        self.controls.push((done, Some(step)));
        self.statement()?;
        self.finish_fallthrough(false)?;
        self.controls.pop();
        Ok(())
    }
    // Keep short switches linear. With more cases, split by the median
    // of the stored i64 patterns. Ordering by those same bits also works
    // for unsigned 64-bit selectors, including values above INT64_MAX.
    fn dispatch(&mut self, tmp: usize, cases: &[(i64, usize)], fallback: usize) {
        if cases.len() <= 6 {
            for &(v, id) in cases {
                self.f
                    .ops
                    .extend([Local(tmp, K::L), Kst(v), Bin(B::Ne, K::L), Jz(id)]);
            }
            self.emit(Jump(fallback));
        } else {
            let (left, right) = cases.split_at(cases.len() / 2);
            let upper = self.label();
            self.f.ops.extend([
                Local(tmp, K::L),
                Kst(right[0].0),
                Bin(B::Lt, K::L),
                Jz(upper),
            ]);
            self.dispatch(tmp, left, fallback);
            self.emit(Label(upper));
            self.dispatch(tmp, right, fallback);
        }
    }
    fn inner(&mut self, block_item: bool) -> Result<()> {
        if self.eat("{") {
            self.scopes.push(Scope::default());
            self.block()?;
            self.close_variable_scope();
            self.scopes.pop();
        } else if self.eat("if") {
            self.condition()?;
            let alt = self.label();
            self.emit(Jz(alt));
            self.statement()?;
            if self.eat("else") {
                let end = self.label();
                self.f.ops.extend([Jump(end), Label(alt)]);
                self.statement()?;
                self.emit(Label(end));
            } else {
                self.emit(Label(alt));
            }
        } else if self.eat("return") {
            if self.s() == ";" {
                if self.ret != VOID {
                    return Err(self.err("missing return value"));
                }
                self.i += 1;
                self.emit(Kst(0));
            } else {
                if self.ret == VOID {
                    return Err(self.err("value returned from void function"));
                }
                let e = self.expr(0)?;
                let t = self.load(e)?;
                self.convert(t, self.ret)?;
                self.need(";")?;
            }
            if self.types.indirect(self.ret) {
                self.emit(RetCopy(self.types.size(self.ret)));
            } else {
                self.emit(Ret);
            }
        } else if self.eat("while") {
            let (head, end) = (self.label(), self.label());
            self.emit(Label(head));
            self.condition()?;
            self.emit(Jz(end));
            self.loop_body(end, head)?;
            self.f.ops.extend([Jump(head), Label(end)]);
        } else if self.eat("do") {
            let (head, test, end) = (self.label(), self.label(), self.label());
            self.emit(Label(head));
            self.loop_body(end, test)?;
            self.need("while")?;
            self.emit(Label(test));
            self.condition()?;
            self.need(";")?;
            self.f.ops.extend([Jz(end), Jump(head), Label(end)]);
        } else if self.eat("for") {
            let (head, body, step, end) = (self.label(), self.label(), self.label(), self.label());
            self.need("(")?;
            self.scopes.push(Scope::default());
            if self.is_type() || self.s() == "[" && self.next() == "[" {
                self.declare(false)?;
            } else {
                self.discard(";")?;
            }
            self.emit(Label(head));
            if !self.eat(";") {
                let e = self.expr(0)?;
                self.truth(e)?;
                self.need(";")?;
                self.emit(Jz(end));
            }
            self.f.ops.extend([Jump(body), Label(step)]);
            self.discard(")")?;
            self.f.ops.extend([Jump(head), Label(body)]);
            self.loop_body(end, step)?;
            self.f.ops.extend([Jump(step), Label(end)]);
            self.close_variable_scope();
            self.scopes.pop();
        } else if self.eat("switch") {
            let (dispatch, end) = (self.label(), self.label());
            let tmp = self.slot(8)?;
            self.emit(Addr(tmp));
            self.need("(")?;
            let e = self.expr(0)?;
            let ty = self.load(e)?;
            self.need(")")?;
            if !integral(ty) {
                return Err(self.err("switch requires integer"));
            }
            self.f.ops.extend([Store(K::L), Pop, Jump(dispatch)]);
            self.controls.push((end, None));
            self.switches.push(Switch {
                ty: promote(ty),
                ..Switch::default()
            });
            self.statement()?;
            self.finish_fallthrough(false)?;
            self.controls.pop();
            let switch = self
                .switches
                .pop()
                .ok_or_else(|| self.err("missing switch"))?;
            self.f.ops.extend([Jump(end), Label(dispatch)]);
            self.dispatch(
                tmp,
                &switch.values.into_iter().collect::<Vec<_>>(),
                switch.default.unwrap_or(end),
            );
            self.emit(Label(end));
        } else if self.eat("case") {
            let n = self.constant()?;
            self.need(":")?;
            let id = self.label();
            let Some(sw) = self.switches.last_mut() else {
                return Err(self.err("case outside switch"));
            };
            // Case labels are compared after conversion to the promoted
            // controlling type. Narrow non-power-of-two precisions too.
            let kind = self.types.kind(sw.ty);
            let n = if let Some(width) = precision(sw.ty) {
                let shift = 64 - width;
                if kind.unsigned() {
                    ((n as u64) << shift >> shift) as i64
                } else {
                    n << shift >> shift
                }
            } else {
                kind.normalize(n)
            };
            if sw.values.insert(n, id).is_some() {
                return Err(self.err("duplicate case"));
            }
            self.emit(Label(id));
            if !block_item {
                self.statement()?;
            }
        } else if self.eat("default") {
            self.need(":")?;
            let id = self.label();
            let Some(sw) = self.switches.last_mut() else {
                return Err(self.err("default outside switch"));
            };
            if sw.default.replace(id).is_some() {
                return Err(self.err("duplicate default"));
            }
            self.emit(Label(id));
            if !block_item {
                self.statement()?;
            }
        } else if self.eat("break") {
            let end = self
                .controls
                .last()
                .ok_or_else(|| self.err("break outside loop or switch"))?
                .0;
            self.emit(Jump(end));
            self.need(";")?;
        } else if self.eat("continue") {
            let step = self
                .controls
                .iter()
                .rev()
                .find_map(|x| x.1)
                .ok_or_else(|| self.err("continue outside loop"))?;
            self.emit(Jump(step));
            self.need(";")?;
        } else if self.eat("goto") {
            let name = self.id()?;
            let id = self.named(name, false)?;
            self.emit(Jump(id));
            self.need(";")?;
        } else if pp::ident(self.s()) && self.next() == ":" {
            let name = self.id()?;
            self.need(":")?;
            let id = self.named(name, true)?;
            self.emit(Label(id));
            if !block_item {
                self.statement()?;
            }
        } else if !self.eat(";") {
            let e = self.expr(0)?;
            self.discard_value(e)?;
            self.need(";")?;
        }
        Ok(())
    }
}
