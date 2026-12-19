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
    pub(super) fn resolve_scopes(&mut self) -> Result<()> {
        if self.variable_scopes.is_empty() && self.fp.changes.is_empty() {
            return Ok(());
        }
        let mut changes = core::mem::take(&mut self.fp.changes).into_iter().peekable();
        let mut fp = super::fenv::State::default();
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
            while changes.peek().is_some_and(|(pos, _)| *pos <= i) {
                fp = changes.next().unwrap().1;
            }
            if let Dispatch(t) = op {
                // The selector precedes the entire switch body. None of
                // its implicit edges may enter a variable-length scope.
                for scope in &scopes {
                    let span = scope.start..scope.end;
                    if !span.contains(&i)
                        && self.f.tables[t]
                            .targets()
                            .any(|l| span.contains(&positions[l]))
                    {
                        return Err(self.err("jump into scope of variably modified declaration"));
                    }
                }
            }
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
            self.emit_with_fp(op, fp)?;
        }
        Ok(())
    }
    pub(super) fn block(&mut self) -> Result<()> {
        // Plain compound statements need only their lexical scope. Keep
        // nesting on the existing scope stack, including VLA cleanups.
        let outer = self.scopes.len();
        self.enter_fp_scope();
        loop {
            if self.eat("}") {
                self.exit_fp_scope();
                if self.scopes.len() == outer {
                    return Ok(());
                }
                self.close_variable_scope();
                self.scopes.pop();
                continue;
            }
            if self.s().is_empty() {
                return Err(self.err("unterminated block"));
            }
            let attrs = self.attributes()?;
            if self.eat("{") {
                self.finish_fallthrough(false)?;
                attrs.check(0, self)?;
                self.scopes.push(Scope::default());
                self.enter_fp_scope();
            } else if self.is_type() && self.next() != ":" {
                self.finish_fallthrough(false)?;
                self.declare_with(false, attrs)?;
            } else {
                self.statement_with(attrs, true)?;
            }
        }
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

        self.nested(|c| c.inner(block_item))?;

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
    fn dispatch(
        &mut self,
        tmp: usize,
        ty: T,
        cases: &[(i64, usize)],
        fallback: usize,
    ) -> Result<()> {
        let branch = |c: &mut Self, v: i64, op: B, id: usize| -> Result<()> {
            c.emit(Local(tmp, K::L));
            if wide(ty) {
                c.emit(Global(v as usize));
                c.wide_compare(ty, op)?;
            } else {
                c.f.ops.extend([Kst(v), Bin(op, K::L)]);
            }
            c.emit(Jz(id));
            Ok(())
        };
        if cases.len() <= 6 {
            for &(v, id) in cases {
                branch(self, v, B::Ne, id)?;
            }
            self.emit(Jump(fallback));
        } else {
            let (left, right) = cases.split_at(cases.len() / 2);
            let upper = self.label();
            branch(self, right[0].0, B::Lt, upper)?;
            self.dispatch(tmp, ty, left, fallback)?;
            self.emit(Label(upper));
            self.dispatch(tmp, ty, right, fallback)?;
        }
        Ok(())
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
                // A fallthrough at the end of the true branch bypasses
                // the other branch. Check the next item after the whole if.
                let pending = self
                    .switches
                    .last_mut()
                    .is_some_and(|sw| core::mem::take(&mut sw.fallthrough));
                self.statement()?;
                if pending && let Some(sw) = self.switches.last_mut() {
                    sw.fallthrough = true;
                }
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
                let t = self.assignment_source(e, t, self.ret);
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
            let end = self.label();
            self.need("(")?;
            let e = self.expr(0)?;
            let ty = self.load(e)?;
            self.need(")")?;
            if !integral(ty) {
                return Err(self.err("switch requires integer"));
            }
            let selector = self.f.ops.len();
            self.emit(Jump(end)); // resolved once all case labels are known
            self.controls.push((end, None));
            self.switches.push(Switch {
                ty: promote(e.arithmetic_type(ty)),
                ..Switch::default()
            });
            self.statement()?;
            self.finish_fallthrough(false)?;
            self.controls.pop();
            let switch = self
                .switches
                .pop()
                .ok_or_else(|| self.err("missing switch"))?;
            let cases = if wide(switch.ty) {
                let desc = self.descriptor(switch.ty);
                let mut values = switch.wide_values.into_iter().collect::<Vec<_>>();
                values.sort_unstable_by(|(a, _), (b, _)| a.cmp_signed(b, desc).cmp(&0));
                values
                    .into_iter()
                    .map(|(v, id)| (self.big_data(v) as i64, id))
                    .collect::<Vec<_>>()
            } else {
                switch.values.into_iter().collect::<Vec<_>>()
            };
            let fallback = switch.default.unwrap_or(end);
            if !wide(switch.ty)
                && let Some(table) = super::super::ir::JumpTable::dense(&cases, fallback)
            {
                self.f.ops[selector] = Dispatch(self.f.tables.len());
                self.f.tables.push(table);
            } else {
                let dispatch = self.label();
                let tmp = self.slot(8)?;
                self.f.ops[selector] = Jump(dispatch);
                self.f.ops.extend([
                    Jump(end),
                    Label(dispatch),
                    Addr(tmp),
                    Swap,
                    Store(K::L),
                    Pop,
                ]);
                self.dispatch(tmp, switch.ty, &cases, fallback)?;
            }
            self.emit(Label(end));
        } else if self.eat("case") {
            let Some(ty) = self.switches.last().map(|s| s.ty) else {
                return Err(self.err("case outside switch"));
            };
            let mark = self.f.ops.len();
            let e = self.expr(2)?;
            let src = self.load(e)?;
            if !integral(src) {
                return Err(self.err("expected integer constant expression"));
            }
            self.convert(src, ty)?;
            self.need(":")?;
            let id = self.label();
            // Match case labels after conversion to the promoted type,
            // retaining all precision bits for duplicate detection.
            let duplicate = if wide(ty) {
                let n = self.fold_wide(mark)?;
                self.switches.last_mut().unwrap().wide_values.insert(n, id)
            } else {
                let n = self.fold(mark)?;
                self.switches.last_mut().unwrap().values.insert(n, id)
            };
            if duplicate.is_some() {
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
