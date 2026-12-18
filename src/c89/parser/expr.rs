use super::*;

impl Compiler {
    pub(super) fn constant(&mut self) -> Result<i64> {
        let start = self.f.ops.len();
        let e = self.expr(2)?;
        if e.place || self.types.kind(e.ty).real() {
            return Err(self.err("expected integer constant expression"));
        }
        let ops = self.f.ops.split_off(start);
        let mut values = Vec::new();
        let mut pc = 0;
        let invalid = || self.err("not a constant expression");
        while let Some(&op) = ops.get(pc) {
            pc += 1;
            match op {
                Kst(v) => values.push(v),
                Bin(b, k) => {
                    let y = values.pop().ok_or_else(invalid)?;
                    let x = values.pop().ok_or_else(invalid)?;
                    values.push(b.eval(k, x, y).ok_or_else(invalid)?);
                }
                Cast(a, b) => {
                    let v = values.pop().ok_or_else(invalid)?;
                    values.push(a.cast(v, b));
                }
                Jz(label) | Jump(label) => {
                    if matches!(op, Jump(_)) || values.pop().ok_or_else(invalid)? == 0 {
                        pc += ops[pc..]
                            .iter()
                            .position(|&x| matches!(x,Label(n) if n==label))
                            .ok_or_else(invalid)?
                            + 1;
                    }
                }
                Label(_) => {}
                _ => return Err(invalid()),
            }
        }
        match values.as_slice() {
            [v] => Ok(*v),
            _ => Err(invalid()),
        }
    }
    pub(super) fn literal(&mut self) -> Result<Vec<u8>> {
        let mut bytes = Vec::new();
        while self.s().starts_with('"') || self.s().starts_with("L\"") {
            bytes.extend(pp::decode(self.s(), self.at())?);
            self.i += 1;
        }
        bytes.push(0);
        Ok(bytes)
    }
    pub(super) fn load(&mut self, e: Expr) -> Result<T> {
        match self.types[e.ty] {
            Type::Vla(t, _) | Type::Array(t, _) => return Ok(self.types.ptr(t)),
            Type::Function { .. } => return Ok(self.types.ptr(e.ty)),
            Type::Record { .. } => return Ok(e.ty),
            _ => {}
        }
        if e.place {
            let k = self.types.kind(e.ty);
            self.emit(Load(k));
            if let Some(b) = e.bits {
                self.f.ops.extend([
                    Kst(32 - i64::from(b.shift + b.width)),
                    Bin(B::Shl, k),
                    Kst(32 - i64::from(b.width)),
                    Bin(B::Shr, k),
                ]);
            }
        }
        Ok(e.ty)
    }
    pub(super) fn store(&mut self, e: Expr) -> Result<()> {
        if !e.place
            || matches!(
                self.types[e.ty],
                Type::Array(..) | Type::Vla(..) | Type::Function { .. } | Type::Void
            )
        {
            return Err(self.err("expected modifiable lvalue"));
        }
        if self.types.record(e.ty) {
            self.emit(Copy(self.types.size(e.ty)));
            return Ok(());
        }
        let k = self.types.kind(e.ty);
        if let Some(bits) = e.bits {
            let mask = (1i64 << bits.width) - 1;
            let tmp = self.slot(4)?;
            self.f.ops.extend([
                Kst(mask),
                Bin(B::And, K::U),
                Addr(tmp),
                Swap,
                Store(K::U),
                Pop,
                Dup,
                Load(K::U),
                Kst(!(mask << bits.shift)),
                Bin(B::And, K::U),
                Local(tmp, K::U),
                Kst(bits.shift as i64),
                Bin(B::Shl, K::U),
                Bin(B::Or, K::U),
                Store(K::U),
                Pop,
                Local(tmp, K::U),
            ]);
        } else {
            self.emit(Store(k));
        }
        Ok(())
    }
    pub(super) fn convert(&mut self, from: T, to: T) -> Result<()> {
        if from == to || to == VOID {
            return Ok(());
        }
        if from == VOID || self.types.record(from) || self.types.record(to) {
            return Err(self.err("incompatible value"));
        }
        if to == BOOL {
            self.f
                .ops
                .extend([Kst(0), Bin(B::Ne, self.types.kind(from))]);
            return Ok(());
        }
        if from == NULLPTR && self.types.element(to).is_some() {
            return Ok(());
        }
        if to == NULLPTR && from <= ULLONG && matches!(self.f.ops.last(), Some(Kst(0))) {
            return Ok(());
        }
        if from == NULLPTR || to == NULLPTR {
            return Err(self.err("invalid nullptr conversion"));
        }
        if self.types.element(to).is_some()
            && from <= DOUBLE
            && !matches!(self.f.ops.last(), Some(Kst(0)))
        {
            return Err(self.err("pointer requires an address or null"));
        }
        if self.types.element(from).is_some()
            && self.types.element(to).is_some()
            && !self.types.compatible(from, to)
        {
            return Err(self.err("incompatible pointer types"));
        }
        let a = self.types.kind(from);
        let b = self.types.kind(to);
        if a != b {
            self.emit(Cast(a, b));
        }
        Ok(())
    }
    pub(super) fn truth(&mut self, e: Expr) -> Result<()> {
        let t = self.load(e)?;
        if t == VOID || self.types.record(t) {
            return Err(self.err("condition needs a scalar"));
        }
        if self.types.kind(t).real() {
            self.f.ops.extend([Kst(0), Bin(B::Ne, K::D)]);
        }
        Ok(())
    }
    pub(super) fn expr(&mut self, min: u8) -> Result<Expr> {
        self.enter()?;
        let mut lhs = self.prefix()?;
        loop {
            let assignment = matches!(
                self.s(),
                "=" | "+=" | "-=" | "*=" | "/=" | "%=" | "<<=" | ">>=" | "&=" | "|=" | "^="
            );
            let p = if assignment {
                1
            } else {
                pp::precedence(self.s())
            };
            if self.s() == "," && min == 0 {
                self.i += 1;
                self.load(lhs)?;
                self.emit(Pop);
                lhs = self.expr(1)?;
                continue;
            }
            if p == 0 || p < min {
                break;
            }
            let op = self.s().to_string();
            self.i += 1;
            if assignment {
                let got = if op != "=" {
                    self.emit(Dup);
                    let a = self.load(lhs)?;
                    self.infix(a, &op[..op.len() - 1], 1)?
                } else {
                    let rhs = self.expr(1)?;
                    self.load(rhs)?
                };
                self.convert(got, lhs.ty)?;
                self.store(lhs)?;
                lhs = val(lhs.ty);
            } else if p == 2 {
                self.truth(lhs)?;
                let (alt, end) = (self.label(), self.label());
                self.emit(Jz(alt));
                let a = self.expr(0)?;
                let yes = self.load(a)?;
                let patch = self.f.ops.len();
                self.need(":")?;
                self.f.ops.extend([Jump(end), Label(alt)]);
                let b = self.expr(2)?;
                let no = self.load(b)?;
                let ty = if yes == NULLPTR && self.types.element(no).is_some() {
                    no
                } else if yes > DOUBLE {
                    yes
                } else if no > DOUBLE {
                    no
                } else {
                    common(yes, no)
                };
                let k = self.types.kind(ty);
                if yes != ty {
                    self.f.ops.insert(patch, Cast(self.types.kind(yes), k));
                }
                if no != ty {
                    self.emit(Cast(self.types.kind(no), k));
                }
                self.emit(Label(end));
                lhs = val(ty);
            } else if matches!(p, 3 | 4) {
                self.truth(lhs)?;
                let (short, end) = (self.label(), self.label());
                if p == 3 {
                    self.f.ops.extend([Kst(0), Bin(B::Eq, K::UL)]);
                }
                self.emit(Jz(short));
                let rhs = self.expr(p + 1)?;
                self.truth(rhs)?;
                self.f.ops.extend([
                    Kst(0),
                    Bin(B::Ne, K::UL),
                    Jump(end),
                    Label(short),
                    Kst(i64::from(p == 3)),
                    Label(end),
                ]);
                lhs = val(INT);
            } else {
                let left = self.load(lhs)?;
                lhs = val(self.infix(left, &op, p + 1)?);
            }
        }
        self.depth -= 1;
        Ok(lhs)
    }
    fn infix(&mut self, a: T, s: &str, min: u8) -> Result<T> {
        let op = B::parse(s).ok_or_else(|| self.err("unknown operator"))?;
        let mark = self.f.ops.len();
        let right = self.expr(min)?;
        let b = self.load(right)?;
        if a == VOID || b == VOID || self.types.record(a) || self.types.record(b) {
            return Err(self.err("invalid operands"));
        }
        let (pa, pb) = (self.types.element(a), self.types.element(b));
        if a == NULLPTR || b == NULLPTR {
            let valid = |t, last: Option<&Op>| {
                t == NULLPTR
                    || self.types.element(t).is_some()
                    || t <= ULLONG && matches!(last, Some(Kst(0)))
            };
            if !matches!(op, B::Eq | B::Ne)
                || !valid(a, self.f.ops[..mark].last())
                || !valid(b, self.f.ops.last())
            {
                return Err(self.err("invalid nullptr operands"));
            }
            self.emit(Bin(op, K::UL));
            return Ok(INT);
        }
        if pa.is_some() || pb.is_some() {
            if op.comparison() {
                self.emit(Bin(op, K::UL));
                return Ok(INT);
            }
            if let (Some(t), Some(_), B::Sub) = (pa, pb, op) {
                self.f.ops.extend([
                    Bin(B::Sub, K::L),
                    Kst(self.types.size(t) as i64),
                    Bin(B::Div, K::L),
                ]);
                return Ok(LONG);
            }
            let (ptr, elem) = match (pa, pb, op) {
                (Some(t), None, B::Add | B::Sub) => (a, t),
                (None, Some(t), B::Add) => {
                    self.emit(Swap);
                    (b, t)
                }
                _ => return Err(self.err("invalid pointer arithmetic")),
            };
            let size = self.types.size(elem);
            if size == 0 {
                return Err(self.err("pointer to incomplete type"));
            }
            if size > 1 {
                self.f.ops.extend([Kst(size as i64), Bin(B::Mul, K::L)]);
            }
            self.emit(Bin(op, K::UL));
            return Ok(ptr);
        }
        let ty = if matches!(op, B::Shl | B::Shr) {
            promote(a)
        } else {
            common(a, b)
        };
        let k = self.types.kind(ty);
        if k.real() && !op.comparison() && !matches!(op, B::Add | B::Sub | B::Mul | B::Div) {
            return Err(self.err("integer operands required"));
        }
        if a != ty {
            self.f.ops.insert(mark, Cast(self.types.kind(a), k));
        }
        self.convert(b, ty)?;
        self.emit(Bin(op, k));
        Ok(if op.comparison() { INT } else { ty })
    }
    fn update(&mut self, e: Expr, inc: bool, post: bool) -> Result<Expr> {
        self.emit(Dup);
        let ty = self.load(e)?;
        if ty == NULLPTR {
            return Err(self.err("cannot increment or decrement nullptr_t"));
        }
        if post {
            self.f.ops.extend([Dup, Rot, Swap]);
        }
        let step = if let Some(t) = self.types.element(ty) {
            self.types.size(t) as i64
        } else if self.types.kind(ty).real() {
            1f64.to_bits() as i64
        } else {
            1
        };
        self.emit(Kst(step));
        self.emit(Bin(if inc { B::Add } else { B::Sub }, self.types.kind(ty)));
        self.store(e)?;
        if post {
            self.emit(Pop);
        }
        Ok(val(ty))
    }
    fn prefix(&mut self) -> Result<Expr> {
        if self.s() == "_Alignof" || self.dialect.standard >= Standard::C23 && self.s() == "alignof"
        {
            self.feature(Feature::Alignof)?;
            self.i += 1;
            self.need("(")?;
            let t = self.type_name()?;
            self.need(")")?;
            if self.types.size(t) == 0 {
                return Err(self.err("alignment of incomplete type"));
            }
            self.emit(Kst(self.types.align(t) as i64));
            return Ok(val(ULONG));
        }
        if self.eat("sizeof") {
            let start = self.f.ops.len();
            let pos = self.i;
            let ty = if self.eat("(") && self.is_type() {
                let t = self.type_name()?;
                self.need(")")?;
                t
            } else {
                self.i = pos;
                self.expr(13)?.ty
            };
            self.f.ops.truncate(start);
            if let Type::Vla(_, slot) = self.types[ty] {
                self.emit(Local(slot - 8, K::UL));
                return Ok(val(ULONG));
            }
            let size = self.types.size(ty);
            if size == 0 {
                return Err(self.err("sizeof incomplete type"));
            }
            self.emit(Kst(size as i64));
            return Ok(val(ULONG));
        }
        if self.s() == "(" {
            self.i += 1;
            if self.is_type() {
                let t = self.type_name()?;
                self.need(")")?;
                if self.s() == "{" {
                    self.feature(Feature::CompoundLiteral)?;
                    let size = self.types.size(t);
                    let addr = if self.scopes.is_empty() {
                        Global(self.data(size)?)
                    } else {
                        Addr(self.slot(size)?)
                    };
                    self.f.ops.extend([addr, Clear(size)]);
                    self.initialize(t, addr, 0, None, false)?;
                    self.emit(addr);
                    return self.postfix(place(t));
                }
                let rhs = self.expr(13)?;
                let from = self.load(rhs)?;
                if t == BOOL || t == NULLPTR || from == NULLPTR {
                    self.convert(from, t)?;
                } else if t != VOID {
                    self.emit(Cast(self.types.kind(from), self.types.kind(t)));
                }
                return Ok(val(t));
            }
            self.i -= 1;
        }
        if matches!(self.s(), "++" | "--" | "*" | "&" | "!" | "-" | "+" | "~") {
            let op = self.s().to_string();
            self.i += 1;
            let e = self.expr(13)?;
            match op.as_str() {
                "++" | "--" => return self.update(e, op == "++", false),
                "&" => {
                    if !e.place || e.bits.is_some() {
                        return Err(self.err("cannot take address"));
                    }
                    return Ok(val(self.types.ptr(e.ty)));
                }
                "*" => {
                    let t = self.load(e)?;
                    return Ok(place(
                        self.types
                            .element(t)
                            .ok_or_else(|| self.err("dereference needs a pointer"))?,
                    ));
                }
                "!" => {
                    self.truth(e)?;
                    self.f.ops.extend([Kst(0), Bin(B::Eq, K::UL)]);
                    return Ok(val(INT));
                }
                _ => {
                    let ty = promote(self.load(e)?);
                    if ty > DOUBLE || ty == VOID {
                        return Err(self.err("invalid unary operand"));
                    }
                    let k = self.types.kind(ty);
                    if op == "-" {
                        if k.real() {
                            self.f.ops.extend([Kst(i64::MIN), Bin(B::Xor, K::L)]);
                        } else {
                            self.f.ops.extend([Kst(-1), Bin(B::Mul, k)]);
                        }
                    }
                    if op == "~" {
                        if k.real() {
                            return Err(self.err("integer required"));
                        }
                        self.f.ops.extend([Kst(-1), Bin(B::Xor, k)]);
                    }
                    return Ok(val(ty));
                }
            }
        }
        let e = self.atom()?;
        self.postfix(e)
    }
    fn postfix(&mut self, mut e: Expr) -> Result<Expr> {
        loop {
            if self.eat("[") {
                let left = self.load(e)?;
                let ptr = self.infix(left, "+", 0)?;
                self.need("]")?;
                e = place(
                    self.types
                        .element(ptr)
                        .ok_or_else(|| self.err("subscript needs an array"))?,
                );
            } else if self.eat("(") {
                e = self.invoke(e)?;
            } else if self.s() == "." || self.s() == "->" {
                let record = if self.eat("->") {
                    let ty = self.load(e)?;
                    self.types
                        .element(ty)
                        .ok_or_else(|| self.err("expected pointer"))?
                } else {
                    self.i += 1;
                    e.ty
                };
                let name = self.id()?;
                let Type::Record { fields, .. } = &self.types[record] else {
                    return Err(self.err("expected struct or union"));
                };
                let f = fields
                    .iter()
                    .find(|f| f.name == name)
                    .ok_or_else(|| self.err("unknown field"))?;
                let offset = f.offset;
                e = Expr {
                    ty: f.ty,
                    place: true,
                    bits: f.bits,
                };
                self.emit(Offset(offset as i64));
            } else if self.s() == "++" || self.s() == "--" {
                let inc = self.s() == "++";
                self.i += 1;
                e = self.update(e, inc, true)?;
            } else {
                break;
            }
        }
        Ok(e)
    }
    fn invoke(&mut self, e: Expr) -> Result<Expr> {
        let ty = self.load(e)?;
        let func = self.types.element(ty).unwrap_or(ty);
        let Type::Function {
            ret,
            params,
            varargs,
            unspecified,
        } = self.types[func].to_owned()
        else {
            return Err(self.err("not callable"));
        };
        let mut required = 0;
        if let Some(Func(id)) = self.f.ops.last()
            && self.module.funcs[*id].name == "printf"
            && self.s().starts_with('"')
        {
            let saved = self.i;
            let bytes = self.literal()?;
            if matches!(self.s(), "," | ")") {
                let mut spec = false;
                for c in bytes {
                    if !spec {
                        spec = c == b'%';
                        continue;
                    }
                    if c == b'*' {
                        required += 1;
                    } else if c == b'%' {
                        spec = false;
                    } else if b"diouxXfeEgGcspn".contains(&c) {
                        required += 1;
                        spec = false;
                    }
                }
            }
            self.i = saved;
        }
        let direct = if let Some(&Func(id)) = self.f.ops.last() {
            self.f.ops.pop();
            Some(id)
        } else {
            None
        };
        let mut argc = 0;
        if !self.eat(")") {
            loop {
                let arg = self.expr(1)?;
                let got = self.load(arg)?;
                if let Some(p) = params.get(argc) {
                    self.convert(got, p.ty)?;
                } else if !varargs && !unspecified {
                    return Err(self.err("too many arguments"));
                }
                argc += 1;
                if !self.eat(",") {
                    break;
                }
            }
            self.need(")")?;
        }
        if (required > 0 && argc <= required) || argc < params.len() {
            return Err(self.err("missing arguments"));
        }
        if self.types.record(ret) {
            let offset = self.slot(self.types.size(ret))?;
            self.emit(Addr(offset));
            argc += 1;
        }
        self.emit(direct.map_or(Call(argc), |id| Direct(id, argc)));
        if let Some(id) = direct
            && id < self.library_end
            && let Some(sym) = self.globals.names.get(&self.module.funcs[id].name)
            && let Type::Function { ret: real, .. } = self.types[sym.ty]
            && real != ret
        {
            self.emit(Cast(self.types.kind(real), self.types.kind(ret)));
        }
        Ok(val(ret))
    }
    fn atom(&mut self) -> Result<Expr> {
        if self.dialect.permits(Feature::Generic) && self.eat("_Generic") {
            self.feature(Feature::Generic)?;
            self.need("(")?;
            let start = self.f.ops.len();
            let operand = self.expr(1)?;
            let got = self.load(operand)?;
            self.f.ops.truncate(start);
            let mut chosen = None;
            let mut fallback = None;
            while self.eat(",") {
                let default = self.eat("default");
                let matches = if default {
                    false
                } else {
                    let ty = self.type_name()?;
                    match (&self.types[got], &self.types[ty]) {
                        (Type::Ptr(x, a), Type::Ptr(y, b)) => {
                            a == b && self.types.compatible(*x, *y)
                        }
                        _ => self.types.compatible(got, ty),
                    }
                };
                self.need(":")?;
                let value = self.expr(1)?;
                let code = self.f.ops.split_off(start);
                if default {
                    fallback = Some((value, code));
                } else if matches && chosen.is_none() {
                    chosen = Some((value, code));
                }
            }
            self.need(")")?;
            let (expr, ops) = chosen
                .or(fallback)
                .ok_or_else(|| self.err("no matching generic association"))?;
            self.f.ops.extend(ops);
            return Ok(expr);
        }
        if self.s() == "(" && self.next() == "{" {
            self.feature(Feature::StatementExpression)?;
            self.i += 2;
            self.scopes.push(Scope::default());
            let mark = self.f.ops.len();
            self.block()?;
            self.scopes.pop();
            self.need(")")?;
            if self.f.ops.len() > mark && matches!(self.f.ops.last(), Some(Pop)) {
                self.f.ops.pop();
                return Ok(val(self.last_expr));
            }
            self.emit(Kst(0));
            return Ok(val(VOID));
        }
        if self.eat("(") {
            let e = self.expr(0)?;
            self.need(")")?;
            return Ok(e);
        }
        if self.dialect.standard.supports(Feature::ModernKeywords) {
            if self.eat("nullptr") {
                self.emit(Kst(0));
                return Ok(val(NULLPTR));
            }
            if matches!(self.s(), "true" | "false") {
                let b = self.s() == "true";
                self.i += 1;
                self.emit(Kst(i64::from(b)));
                return Ok(val(BOOL));
            }
        }
        if self.dialect.standard.supports(Feature::FunctionName)
            && self.s() == "__func__"
            && !self.f.name.is_empty()
        {
            self.i += 1;
            let len = self.f.name.len() + 1;
            let addr = if let Some(n) = self.func_name {
                n
            } else {
                let mut bytes = self.f.name.as_bytes().to_vec();
                bytes.push(0);
                let n = self.module.data(&bytes);
                self.func_name = Some(n);
                n
            };
            self.emit(Global(addr));
            return Ok(place(self.types.add(Type::Array(CHAR, len))));
        }
        let token = self.s();
        if token.starts_with('"') || token.starts_with("L\"") {
            let wide = token.starts_with('L');
            let mut bytes = self.literal()?;
            let len = bytes.len();
            if wide {
                bytes = bytes
                    .into_iter()
                    .flat_map(|x| i32::from(x).to_le_bytes())
                    .collect();
            }
            let offset = self.module.data(&bytes);
            self.emit(Global(offset));
            return Ok(place(
                self.types
                    .add(Type::Array(if wide { INT } else { CHAR }, len)),
            ));
        }
        if token.starts_with('\'') || token.starts_with("L'") {
            let bytes = pp::decode(token, self.at())?;
            if bytes.len() != 1 {
                return Err(self.err("expected one character"));
            }
            self.i += 1;
            self.emit(Kst(i64::from(bytes[0])));
            return Ok(val(INT));
        }
        if token.starts_with('.') || token.as_bytes().first().is_some_and(u8::is_ascii_digit) {
            let (ty, v) = if let Some(v) = pp::number(token) {
                let long = token.contains(['l', 'L']);
                let unsigned = token.contains(['u', 'U']);
                let ty = if token.contains("ll") || token.contains("LL") {
                    if unsigned || v > i64::MAX as u64 {
                        ULLONG
                    } else {
                        LLONG
                    }
                } else if long || v > u32::MAX as u64 {
                    if unsigned || v > i64::MAX as u64 {
                        ULONG
                    } else {
                        LONG
                    }
                } else if unsigned || v > i32::MAX as u64 && token.starts_with('0') {
                    UINT
                } else if v > i32::MAX as u64 {
                    LONG
                } else {
                    INT
                };
                (ty, v as i64)
            } else {
                if !token.contains(['.', 'e', 'E']) {
                    return Err(self.err("invalid integer constant"));
                }
                let x = token
                    .strip_suffix(['F', 'f', 'L', 'l'])
                    .unwrap_or(token)
                    .parse::<f64>()
                    .map_err(|_| self.err("invalid number"))?;
                if token.ends_with(['f', 'F']) {
                    (FLOAT, ((x as f32) as f64).to_bits() as i64)
                } else {
                    (DOUBLE, x.to_bits() as i64)
                }
            };
            self.i += 1;
            self.emit(Kst(v));
            return Ok(val(ty));
        }
        let at = self.at();
        let name = self.id()?;
        if name == "__rcc_va" {
            self.need("(")?;
            self.need(")")?;
            self.emit(Va);
            return Ok(val(self.types.ptr(CHAR)));
        }
        if name == "__rcc_offset" {
            self.need("(")?;
            let t = self.type_name()?;
            self.need(",")?;
            let n = self.id()?;
            self.need(")")?;
            let Type::Record { fields, .. } = &self.types[t] else {
                return Err(self.err("offsetof requires record"));
            };
            let off = fields
                .iter()
                .find(|f| f.name == n)
                .ok_or_else(|| self.err("unknown field"))?
                .offset;
            self.emit(Kst(off as i64));
            return Ok(val(ULONG));
        }
        if let Some(sys) = match name.as_str() {
            "__read" => Some(Sys::Read),
            "__write" => Some(Sys::Write),
            "__open" => Some(Sys::Open),
            "__close" => Some(Sys::Close),
            "__seek" => Some(Sys::Seek),
            "__delete" => Some(Sys::Delete),
            "__rename" => Some(Sys::Rename),
            "__env" => Some(Sys::Env),
            "__clock" => Some(Sys::Clock),
            "__time" => Some(Sys::Time),
            "__exit" => Some(Sys::Exit),
            "__heap" => Some(Sys::Heap),
            "__shell" => Some(Sys::Shell),
            "__save" => Some(Sys::Save),
            "__restore" => Some(Sys::Restore),
            "__argc" => Some(Sys::Argc),
            "__argv" => Some(Sys::Argv),
            _ => None,
        } {
            self.need("(")?;
            let n = match sys {
                Sys::Read | Sys::Write | Sys::Open | Sys::Seek => 3,
                Sys::Restore | Sys::Rename => 2,
                Sys::Argc | Sys::Argv | Sys::Clock | Sys::Env | Sys::Time | Sys::Heap => 0,
                _ => 1,
            };
            for i in 0..n {
                if i > 0 {
                    self.need(",")?;
                }
                let e = self.expr(1)?;
                self.load(e)?;
            }
            self.need(")")?;
            self.emit(Trap(sys));
            return Ok(val(LONG));
        }
        let sym = if let Some(s) = self.lookup(&name) {
            s
        } else if self.s() == "(" {
            self.feature(Feature::ImplicitCall)?;
            let ty = self.types.add(Type::Function {
                ret: INT,
                params: Vec::new(),
                varargs: false,
                unspecified: true,
            });
            let id = self.prototype(&name, ty, false)?;
            Symbol {
                ty,
                loc: Loc::Function(id),
            }
        } else {
            return Err(error(at, format!("undeclared variable '{name}'")));
        };
        match sym.loc {
            Loc::Alias => return Err(self.err("type used as expression")),
            Loc::Dynamic(slot) => self.emit(Local(slot, K::UL)),
            Loc::Local(n) => self.emit(Addr(n)),
            Loc::Global(n) => {
                if self.globals.names.contains_key(&name) {
                    self.external.entry(name).or_default().push(at);
                }
                self.emit(Global(n));
            }
            Loc::Constant(n) => {
                self.emit(Kst(n));
                return Ok(val(sym.ty));
            }
            Loc::Function(n) => self.emit(Func(n)),
        }
        Ok(place(sym.ty))
    }
}
