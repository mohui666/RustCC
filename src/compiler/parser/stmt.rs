use super::*;
impl Compiler {
    pub(super) fn block(&mut self) -> Result<()> {
        while self.is_type() {
            self.declare(false)?;
        }
        while !self.eat("}") {
            if self.s().is_empty() {
                return Err(self.err("unterminated block"));
            }
            self.attributes()?;
            if self.is_type() && self.next() != ":" {
                self.declare(false)?;
            } else {
                self.statement()?;
            }
        }
        Ok(())
    }
    fn discard(&mut self, end: &str) -> Result<()> {
        if !self.eat(end) {
            let e = self.expr(0)?;
            self.load(e)?;
            self.emit(Pop);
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
        self.enter()?;
        self.attributes()?;
        self.inner()?;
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
        self.controls.pop();
        Ok(())
    }
    fn inner(&mut self) -> Result<()> {
        if self.eat("{") {
            self.scopes.push(Scope::default());
            self.block()?;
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
            if self.eat(";") {
                self.emit(Kst(0));
            } else {
                let e = self.expr(0)?;
                let t = self.load(e)?;
                self.convert(t, self.ret)?;
                self.need(";")?;
            }
            if self.types.record(self.ret) {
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
            if self.is_type() {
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
            self.switches.push(Switch::default());
            self.statement()?;
            self.controls.pop();
            let switch = self
                .switches
                .pop()
                .ok_or_else(|| self.err("missing switch"))?;
            self.f.ops.extend([Jump(end), Label(dispatch)]);
            for (v, id) in switch.values {
                self.f
                    .ops
                    .extend([Local(tmp, K::L), Kst(v), Bin(B::Ne, K::L), Jz(id)]);
            }
            self.f
                .ops
                .extend([Jump(switch.default.unwrap_or(end)), Label(end)]);
        } else if self.eat("case") {
            let n = self.constant()?;
            self.need(":")?;
            let id = self.label();
            let Some(sw) = self.switches.last_mut() else {
                return Err(self.err("case outside switch"));
            };
            if sw.values.iter().any(|&(v, _)| v == n) {
                return Err(self.err("duplicate case"));
            }
            sw.values.push((n, id));
            self.emit(Label(id));
            if self.s() != "}" && !self.is_type() {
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
            if self.s() != "}" && !self.is_type() {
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
            if self.s() != "}" && !self.is_type() {
                self.statement()?;
            }
        } else if !self.eat(";") {
            let e = self.expr(0)?;
            self.load(e)?;
            self.emit(Pop);
            self.need(";")?;
        }
        Ok(())
    }
}
