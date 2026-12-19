use super::*;

impl Compiler {
    pub(super) fn byte_count(&mut self, t: T) {
        match self.types[t] {
            Type::Vla(_, slot) => self.emit(Local(slot, K::UL)),
            _ => self.emit(Kst(self.types.size(t) as i64)),
        }
    }
    pub(super) fn constant(&mut self) -> Result<i64> {
        self.integer_constant().map(|(v, _)| v)
    }
    pub(super) fn integer_constant(&mut self) -> Result<(i64, T)> {
        let start = self.f.ops.len();
        let e = self.expr(2)?;
        if e.frozen.is_some() {
            self.load(e)?;
        }
        if e.place && e.frozen.is_none() || !integral(e.ty) {
            return Err(self.err("expected integer constant expression"));
        }
        if wide(e.ty) {
            let n = self.fold_wide(start)?;
            let desc = self.descriptor(e.ty);
            if !n.fits(desc, if n.negative(desc) { -64 } else { 64 }) {
                return Err(self.err("integer constant out of range"));
            }
            return Ok((
                n.low(),
                if n.negative(desc) || n.low() >= 0 {
                    LLONG
                } else {
                    ULLONG
                },
            ));
        }
        Ok((self.fold(start)?, e.ty))
    }
    pub(super) fn string_type(&self) -> Option<T> {
        let (prefix, _) = self.s().split_once('"')?;
        match prefix {
            "" => Some(CHAR),
            "u8" => Some(UCHAR),
            "L" => Some(INT),
            "u" => Some(USHORT),
            "U" => Some(UINT),
            _ => None,
        }
    }
    pub(super) fn string_data(&mut self) -> Result<(T, Vec<u8>)> {
        let mut ty = CHAR;
        let start = self.i;
        while let Some(next) = self.string_type() {
            if next != CHAR {
                if ty != CHAR && ty != next {
                    return Err(self.err("mixed string prefixes"));
                }
                ty = next;
            }
            self.i += 1;
        }
        let end = self.i;
        let mut bytes = Vec::new();
        let width = self.types.size(ty);
        self.i = start;
        while self.i < end {
            pp::append_literal(self.s(), self.at(), width, &mut bytes)?;
            self.i += 1;
        }
        bytes.resize(bytes.len() + width, 0);
        Ok((ty, bytes))
    }
    pub(super) fn literal(&mut self) -> Result<Vec<u8>> {
        Ok(self.string_data()?.1)
    }
    fn access(&mut self, e: Expr) {
        if e.place && (e.qualifiers.volatile() || self.types.member_qualifiers(e.ty).volatile()) {
            self.f.volatile = true;
            self.emit(Volatile);
        }
    }
    pub(super) fn load(&mut self, e: Expr) -> Result<T> {
        self.access(e);
        if let Type::Atomic(base) = self.types[e.ty] {
            if e.place {
                self.atomic_load(base)?;
            }
            return Ok(base);
        }
        if wide(e.ty) {
            return self.wide_load(e);
        }
        match self.types[e.ty] {
            Type::Vla(..) | Type::Array(..) if e.register => {
                return Err(self.err("cannot take address of register object"));
            }
            Type::Vla(t, _) | Type::Array(t, _) => return Ok(self.types.pointer(t, e.qualifiers)),
            Type::Function { .. } => return Ok(self.types.ptr(e.ty)),
            Type::Record { .. } => return Ok(e.ty),
            Type::Complex(t) => {
                if let Some(frozen) = e.frozen {
                    let members = &self.constants[frozen.object];
                    let x = members.word(frozen.offset, 0);
                    let y = members.word(frozen.offset + self.types.size(t), 0);
                    self.f.ops.truncate(frozen.start);
                    self.f.ops.extend([Kst(x), Kst(y)]);
                    self.pair(e.ty)?;
                }
                return Ok(e.ty);
            }
            _ => {}
        }
        if let Some(frozen) = e.frozen {
            let value =
                self.constants[frozen.object].word(frozen.offset, e.bits.map_or(0, |b| b.shift));
            self.f.ops.truncate(frozen.start);
            self.emit(Kst(value));
            return Ok(e.ty);
        }
        if e.place {
            let k = self.types.kind(e.ty);
            self.emit(Load(k));
            if let Some(b) = e.bits {
                self.f.ops.extend([
                    Kst(64 - i64::from(b.shift + b.width)),
                    Bin(B::Shl, K::UL),
                    Kst(64 - i64::from(b.width)),
                    Bin(B::Shr, if k.unsigned() { K::UL } else { K::L }),
                ]);
            }
        }
        Ok(e.ty)
    }
    pub(super) fn store(&mut self, e: Expr) -> Result<()> {
        self.access(e);
        if !e.lvalue()
            || e.qualifiers.readonly()
            || matches!(
                self.types[e.ty],
                Type::Array(..) | Type::Vla(..) | Type::Function { .. } | Type::Void
            )
        {
            return Err(self.err("expected modifiable lvalue"));
        }
        if let Type::Atomic(base) = self.types[e.ty] {
            self.atomic_write(base, false)?;
            return Ok(());
        }
        if wide(e.ty)
            && let Some(bits) = e.bits
        {
            return self.wide_store(e.ty, bits);
        }
        if self.types.indirect(e.ty) {
            self.emit(Copy(self.types.size(e.ty)));
            return Ok(());
        }
        let k = self.types.kind(e.ty);
        if let Some(bits) = e.bits {
            let mask = (u64::MAX >> (64 - bits.width)) as i64;
            let tmp = self.slot(8)?;
            self.f.ops.extend([
                Kst(mask),
                Bin(B::And, K::UL),
                Addr(tmp),
                Swap,
                Store(K::UL),
                Pop,
                Dup,
                Load(k),
                Kst(!(mask << bits.shift)),
                Bin(B::And, K::UL),
                Local(tmp, K::UL),
                Kst(bits.shift as i64),
                Bin(B::Shl, K::UL),
                Bin(B::Or, K::UL),
                Store(k),
                Pop,
                Local(tmp, K::UL),
            ]);
            if !k.unsigned() && bits.width < 64 {
                let shift = 64 - i64::from(bits.width);
                self.f
                    .ops
                    .extend([Kst(shift), Bin(B::Shl, K::L), Kst(shift), Bin(B::Shr, K::L)]);
            }
        } else {
            self.emit(Store(k));
        }
        Ok(())
    }
    pub(super) fn narrow(&mut self, t: T) {
        if let Some(width) = precision(t)
            && width <= 64
        {
            let k = self.types.kind(t);
            let shift = (k.size() * 8 - width) as i64;
            if shift != 0 {
                if k.unsigned() {
                    self.f
                        .ops
                        .extend([Kst(((1u64 << width) - 1) as i64), Bin(B::And, k)]);
                } else {
                    self.f
                        .ops
                        .extend([Kst(shift), Bin(B::Shl, k), Kst(shift), Bin(B::Shr, k)]);
                }
            }
        }
    }
    fn null_constant(&self, e: Expr, t: T, end: usize) -> bool {
        t == NULLPTR
            || e.form == Form::VoidNull
            || integral(t) && e.form != Form::NonIce && self.constant_zero(e.start, end)
    }
    // Replace wide integer values with a machine null, never the
    // address of the wide zero. The full expression has been checked.
    fn lower_null(&mut self, e: Expr, t: T, end: usize) {
        if wide(t) {
            self.f.ops.splice(e.start..end, [Kst(0)]);
        }
    }
    pub(super) fn assignment_source(&mut self, e: Expr, from: T, to: T) -> T {
        let to = self.types.unqualified(to);
        let end = self.f.ops.len();
        if (to == NULLPTR || matches!(self.types[to], Type::Ptr(..)))
            && self.null_constant(e, from, end)
        {
            self.lower_null(e, from, end);
            NULLPTR
        } else {
            from
        }
    }
    pub(super) fn convert(&mut self, from: T, to: T) -> Result<()> {
        let to = self.types.unqualified(to);
        let from = self.types.unqualified(from);
        if to == VOID || self.types.compatible(from, to) {
            return Ok(());
        }
        if complex(from) || complex(to) {
            return self.convert_complex(from, to);
        }
        if from == VOID || self.types.record(from) || self.types.record(to) {
            return Err(self.err("incompatible value"));
        }
        if (wide(from) || wide(to)) && arithmetic(from) && arithmetic(to) {
            return self.wide_convert(from, to);
        }
        if underlying(to) == BOOL {
            self.f
                .ops
                .extend([Kst(0), Bin(B::Ne, self.types.kind(from))]);
            return Ok(());
        }
        if self.types.element(to).is_some() && from == NULLPTR {
            return Ok(());
        }
        if from == NULLPTR || to == NULLPTR {
            return Err(self.err("invalid nullptr conversion"));
        }
        if self.types.element(to).is_some() && arithmetic(from) {
            return Err(self.err("pointer requires an address or null"));
        }
        if let (Type::Ptr(src, src_qualifiers), Type::Ptr(dst, dst_qualifiers)) =
            (&self.types[from], &self.types[to])
        {
            let object_void = (*src == VOID && !self.types.function(*dst))
                || (*dst == VOID && !self.types.function(*src));
            if !dst_qualifiers.contains(*src_qualifiers)
                || !object_void && !self.types.compatible(*src, *dst)
            {
                return Err(self.err("incompatible pointer types"));
            }
        } else if matches!(self.types[from], Type::Ptr(..))
            && !matches!(self.types[to], Type::Ptr(..))
        {
            return Err(self.err("pointer requires pointer destination"));
        }
        let a = self.types.kind(from);
        let b = self.types.kind(to);
        if a != b {
            self.emit(Cast(a, b));
        }
        self.narrow(to);
        Ok(())
    }
    pub(super) fn truth(&mut self, e: Expr) -> Result<()> {
        let t = self.load(e)?;
        if t == VOID || self.types.record(t) {
            return Err(self.err("condition needs a scalar"));
        }
        if wide(t) {
            return self.wide_convert(t, BOOL);
        }
        if complex(t) {
            return self.convert_complex(t, BOOL);
        }
        if self.types.kind(t).real() {
            self.f.ops.extend([Kst(0), Bin(B::Ne, self.types.kind(t))]);
        }
        Ok(())
    }
    pub(super) fn expr(&mut self, min: u8) -> Result<Expr> {
        let start = self.f.ops.len();
        let mut result = self.nested(|c| c.expr_inner(min))?;
        result.start = start;
        Ok(result)
    }
    fn expr_inner(&mut self, min: u8) -> Result<Expr> {
        // Grouping has no intermediate value of its own. Collapse opening
        // parentheses, restoring postfix priority at every closing one.
        let mut groups = 0usize;
        while self.eat("(") {
            if self.is_type() {
                self.i -= 1;
                break;
            }
            groups += 1;
        }
        let start = self.f.ops.len();
        let mut lhs = self.prefix()?;
        loop {
            let min = if groups == 0 { min } else { 0 };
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
                self.discard_value(lhs)?;
                // Both operands undergo value conversion. Even a plain
                // identifier on the right cannot make a comma expression
                // an lvalue, array designator or bit-field.
                let right = self.expr(1)?;
                lhs = Expr {
                    must_use: right.must_use,
                    call_at: right.call_at,
                    ..val(self.load(right)?)
                };
                continue;
            }
            if p == 0 || p < min {
                if groups > 0 {
                    self.need(")")?;
                    groups -= 1;
                    lhs = self.postfix(lhs)?;
                    continue;
                }
                break;
            }
            let op = self.s().to_string();
            self.i += 1;
            if assignment && op != "=" && matches!(self.types[lhs.ty], Type::Atomic(_)) {
                let rhs = self.expr(1)?;
                let ty = self.load(rhs)?;
                let bin = B::parse(&op[..op.len() - 1]).unwrap();
                lhs = self.atomic_modify(lhs, bin, ty, false)?;
            } else if assignment {
                let got = if op != "=" {
                    self.emit(Dup);
                    let a = lhs.arithmetic_type(self.load(lhs)?);
                    self.infix(a, &op[..op.len() - 1], 1)?
                } else {
                    let rhs = self.expr(1)?;
                    let actual = self.load(rhs)?;
                    self.assignment_source(rhs, actual, lhs.ty)
                };
                self.convert(got, lhs.ty)?;
                if self.types.member_qualifiers(lhs.ty).readonly() {
                    return Err(self.err("expected modifiable lvalue"));
                }
                self.store(lhs)?;
                lhs = val(self.types.unqualified(lhs.ty));
            } else if p == 2 {
                self.truth(lhs)?;
                let (alt, end) = (self.label(), self.label());
                self.emit(Jz(alt));
                let a = self.expr(0)?;
                let yes = a.arithmetic_type(self.load(a)?);
                let patch = self.f.ops.len();
                self.need(":")?;
                self.f.ops.extend([Jump(end), Label(alt)]);
                let b = self.expr(2)?;
                let no = b.arithmetic_type(self.load(b)?);
                let ty = match (&self.types[yes], &self.types[no]) {
                    (Type::Ptr(..), _) if self.null_constant(b, no, self.f.ops.len()) => yes,
                    (_, Type::Ptr(..)) if self.null_constant(a, yes, patch) => no,
                    (&Type::Ptr(a, qa), &Type::Ptr(b, qb)) => {
                        let pointee = if self.types.compatible(a, b) {
                            self.types.composite(a, b)
                        } else if a == VOID && !self.types.function(b)
                            || b == VOID && !self.types.function(a)
                        {
                            VOID
                        } else {
                            return Err(self.err("incompatible conditional pointers"));
                        };
                        self.types.pointer(pointee, qa | qb)
                    }
                    _ if arithmetic(yes) && arithmetic(no) => common(yes, no),
                    _ if yes == no => yes,
                    (Type::Record { .. }, Type::Record { .. })
                        if self.types.compatible(yes, no) =>
                    {
                        self.types.composite(yes, no)
                    }
                    _ => return Err(self.err("invalid conditional operands")),
                };
                if matches!(self.types[ty], Type::Ptr(..)) {
                    self.lower_null(b, no, self.f.ops.len());
                    self.lower_null(a, yes, patch);
                }
                if arithmetic(ty) {
                    self.convert(no, ty)?;
                    if yes != ty {
                        let rest = self.f.ops.split_off(patch);
                        self.convert(yes, ty)?;
                        self.f.ops.extend(rest);
                    }
                }
                self.emit(Label(end));
                let non_ice = !lhs.ice_operand() || !a.ice_operand() || !b.ice_operand();
                lhs = val(ty);
                if non_ice {
                    lhs.form = Form::NonIce;
                }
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
                let non_ice = !lhs.ice_operand() || !rhs.ice_operand();
                lhs = val(INT);
                if non_ice {
                    lhs.form = Form::NonIce;
                }
            } else {
                let left = lhs.arithmetic_type(self.load(lhs)?);
                lhs.start = start;
                let mark = self.f.ops.len();
                let rhs = self.expr(p + 1)?;
                let right = rhs.arithmetic_type(self.load(rhs)?);
                let bin = B::parse(&op).ok_or_else(|| self.err("unknown operator"))?;
                let (mut a, mut b) = (left, right);
                if matches!(bin, B::Eq | B::Ne) {
                    b = self.assignment_source(rhs, right, left);
                    if (right == NULLPTR || matches!(self.types[right], Type::Ptr(..)))
                        && self.null_constant(lhs, left, mark)
                    {
                        self.lower_null(lhs, left, mark);
                        a = NULLPTR;
                    }
                }
                let ty = self.combine(a, b, bin, mark)?;
                let non_ice = !lhs.ice_operand() || !rhs.ice_operand();
                lhs = val(ty);
                if non_ice {
                    lhs.form = Form::NonIce;
                }
            }
        }

        Ok(lhs)
    }
    fn infix(&mut self, a: T, s: &str, min: u8) -> Result<T> {
        let op = B::parse(s).ok_or_else(|| self.err("unknown operator"))?;
        let mark = self.f.ops.len();
        let right = self.expr(min)?;
        let b = right.arithmetic_type(self.load(right)?);
        self.combine(a, b, op, mark)
    }
    pub(super) fn combine(&mut self, a: T, b: T, op: B, mark: usize) -> Result<T> {
        if complex(a) || complex(b) {
            return self.complex_binary(a, b, op);
        }
        if a == VOID || b == VOID || self.types.record(a) || self.types.record(b) {
            return Err(self.err("invalid operands"));
        }
        let (pa, pb) = (self.types.element(a), self.types.element(b));
        if a == NULLPTR || b == NULLPTR {
            if !matches!(op, B::Eq | B::Ne)
                || pa.is_none() && a != NULLPTR
                || pb.is_none() && b != NULLPTR
            {
                return Err(self.err("invalid nullptr operands"));
            }
            self.emit(Bin(op, K::UL));
            return Ok(INT);
        }
        if pa.is_some() || pb.is_some() {
            if op.comparison() {
                let eq = matches!(op, B::Eq | B::Ne);
                let compatible = matches!((pa,pb),(Some(x),Some(y)) if self.types.compatible(x,y) &&
                    (eq || !self.types.function(x)) || eq && (x==VOID && !self.types.function(y) || y==VOID && !self.types.function(x)));
                if !compatible {
                    return Err(self.err("incompatible pointer comparison"));
                }
                self.emit(Bin(op, K::UL));
                return Ok(INT);
            }
            if let (Some(t), Some(y), B::Sub) = (pa, pb, op) {
                if !self.types.compatible(t, y) || self.types.size(t) == 0 || self.types.function(t)
                {
                    return Err(self.err("invalid pointer subtraction"));
                }
                self.emit(Bin(B::Sub, K::L));
                self.byte_count(t);
                self.emit(Bin(B::Div, K::L));
                return Ok(LONG);
            }
            let (ptr, elem) = match (pa, pb, op) {
                (Some(t), None, B::Add | B::Sub) if integral(b) => (a, t),
                (None, Some(t), B::Add) if integral(a) => {
                    self.emit(Swap);
                    (b, t)
                }
                _ => return Err(self.err("invalid pointer arithmetic")),
            };
            let size = self.types.size(elem);
            if size == 0 {
                return Err(self.err("pointer to incomplete type"));
            }
            if wide(a) || wide(b) {
                self.emit(Load(K::UL));
            }
            if size > 1 {
                self.byte_count(elem);
                self.emit(Bin(B::Mul, K::L));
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
        if matches!(op, B::Shl | B::Shr) && !integral(b) {
            return Err(self.err("integer operands required"));
        }
        if wide(a) || wide(b) {
            return self.wide_binary(a, b, ty, op, mark);
        }
        if a != ty {
            self.f.ops.insert(mark, Cast(self.types.kind(a), k));
        }
        if !matches!(op, B::Shl | B::Shr) {
            self.convert(b, ty)?;
        }
        self.emit(Bin(op, k));
        if !op.comparison() {
            self.narrow(ty);
        }
        Ok(if op.comparison() { INT } else { ty })
    }
    fn update(&mut self, e: Expr, inc: bool, post: bool) -> Result<Expr> {
        if self.types.indirect(self.types.unqualified(e.ty)) && !wide(self.types.unqualified(e.ty))
        {
            return Err(self.err("increment requires a real or pointer operand"));
        }
        if matches!(self.types[e.ty], Type::Atomic(_)) {
            self.emit(Kst(1));
            return self.atomic_modify(e, if inc { B::Add } else { B::Sub }, INT, post);
        }
        self.emit(Dup);
        let ty = self.load(e)?;
        if ty == NULLPTR {
            return Err(self.err("cannot increment or decrement nullptr_t"));
        }
        if post {
            self.f.ops.extend([Dup, Rot, Swap]);
        }
        if let Some(t) = self.types.element(ty) {
            if self.types.size(t) == 0 {
                return Err(self.err("pointer to incomplete type"));
            }
            self.byte_count(t);
        } else if self.types.kind(ty).real() {
            self.emit(Kst(K::I.cast(1, self.types.kind(ty))));
        } else {
            self.emit(Kst(1));
        }
        if wide(ty) {
            self.convert(INT, ty)?;
            self.wide_eval(ty, i64::from(!inc))?;
        } else {
            self.emit(Bin(if inc { B::Add } else { B::Sub }, self.types.kind(ty)));
        }
        if underlying(ty) == BOOL {
            self.f.ops.extend([Kst(0), Bin(B::Ne, K::U8)]);
        }
        self.narrow(ty);
        self.store(e)?;
        if post {
            self.emit(Pop);
        }
        Ok(val(ty))
    }
    fn prefix(&mut self) -> Result<Expr> {
        if self.s() == "_Alignof" || self.s() == "alignof" {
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
            let type_operand = self.eat("(") && self.is_type() && {
                // sizeof (T){...} applies to a postfix expression.
                let mut depth = 1;
                let mut literal = false;
                for (i, w) in self.ts.iter().enumerate().skip(self.i) {
                    if w.s == "(" {
                        depth += 1;
                    }
                    if w.s == ")" {
                        depth -= 1;
                        if depth == 0 {
                            literal = self.ts.get(i + 1).is_some_and(|n| n.s == "{");
                            break;
                        }
                    }
                }
                !literal
            };
            let ty = if type_operand {
                let t = self.type_name()?;
                self.need(")")?;
                t
            } else {
                self.i = pos;
                let e = self.expr(13)?;
                if e.bits.is_some() {
                    return Err(self.err("sizeof on bit-field"));
                }
                e.ty
            };
            if let Type::Vla(_, slot) = self.types[ty] {
                if !type_operand {
                    self.emit(Pop);
                }
                self.emit(Local(slot, K::UL));
                return Ok(val(ULONG));
            }
            self.f.ops.truncate(start);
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
                let cast = self.cast_type()?;
                let t = cast.ty;
                let qualifiers = self.qualifiers.freeze(cast.frozen);
                if cast.frozen
                    && (!(qualifiers | self.types.member_qualifiers(t)).allows_constexpr()
                        || self.types.variable(t))
                {
                    return Err(self.err("invalid constexpr declaration"));
                }
                self.need(")")?;
                if self.s() == "{" {
                    let e = self.compound_literal(cast, qualifiers)?;
                    return self.postfix(e);
                }
                if cast.persistent || cast.register || cast.frozen || cast.alignment.is_some() {
                    return Err(self.err("storage class requires compound literal"));
                }
                let rhs = self.expr(13)?;
                let from = self.load(rhs)?;
                let t = self.types.unqualified(t);
                if t != VOID {
                    let ptr = |ty| matches!(self.types[ty], Type::Ptr(..));
                    let scalar = |ty| arithmetic(ty) || ptr(ty) || ty == NULLPTR;
                    if !scalar(t) || !scalar(from) {
                        return Err(self.err("cast requires scalar operands"));
                    }
                    let float = |ty| arithmetic(ty) && !integral(ty);
                    if ptr(from) && float(t) || float(from) && ptr(t) {
                        return Err(self.err("cast between pointer and floating type"));
                    }
                }
                let form = if matches!(self.types[t], Type::Ptr(VOID, Qualifiers::NONE))
                    && integral(from)
                    && self.null_constant(rhs, from, self.f.ops.len())
                {
                    Form::VoidNull
                } else if integral(t)
                    && (rhs.form == Form::NonIce
                        || !integral(from)
                            && rhs.form != Form::FloatLiteral
                            && rhs.frozen.is_none())
                {
                    Form::NonIce
                } else {
                    Form::Ordinary
                };
                let from = if t == NULLPTR {
                    self.assignment_source(rhs, from, t)
                } else {
                    from
                };
                if underlying(t) == BOOL
                    || t == NULLPTR
                    || from == NULLPTR
                    || complex(from)
                    || complex(t)
                {
                    self.convert(from, t)?;
                } else if t != VOID && (wide(t) || wide(from)) {
                    self.wide_convert(from, t)?;
                } else if t != VOID
                    && !(self.types.element(from).is_some() && self.types.element(t).is_some())
                {
                    self.emit(Cast(self.types.kind(from), self.types.kind(t)));
                    self.narrow(t);
                }
                return Ok(Expr { form, ..val(t) });
            }
            self.i -= 1;
        }
        const PREFIX: [&str; 8] = ["++", "--", "*", "&", "!", "-", "+", "~"];
        let begin = self.i;
        while PREFIX.contains(&self.s()) {
            self.i += 1;
        }
        if self.i != begin {
            let mut i = self.i;
            let mut e = self.expr(13)?;
            while i > begin {
                i -= 1;
                let op = PREFIX.into_iter().find(|&x| self.ts[i].s == x).unwrap();
                let disqualify = matches!(op, "!" | "+" | "-" | "~") && !e.ice_operand();
                if op == "!" {
                    let end = i;
                    while i > begin && self.ts[i - 1].s == "!" {
                        i -= 1;
                    }
                    self.truth(e)?;
                    let cmp = if (end - i).is_multiple_of(2) {
                        B::Eq
                    } else {
                        B::Ne
                    };
                    self.f.ops.extend([Kst(0), Bin(cmp, K::UL)]);
                    e = val(INT);
                } else {
                    e = self.unary(op, e)?;
                }
                if disqualify {
                    e.form = Form::NonIce;
                }
            }
            return Ok(e);
        }
        let e = self.atom()?;
        self.postfix(e)
    }
    fn compound_literal(
        &mut self,
        cast: super::decl::Cast,
        qualifiers: Qualifiers,
    ) -> Result<Expr> {
        let mut t = cast.ty;
        let start = self.f.ops.len();
        let hoist = cast.persistent && !self.f.name.is_empty();
        if cast.persistent {
            self.inline_static(qualifiers.readonly());
        }
        if hoist {
            core::mem::swap(&mut self.f, &mut self.init);
        }
        let pending = if matches!(self.types[t], Type::Array(_, 0)) {
            let p = self.pending(true, cast.frozen);
            t = self.infer_array(t, &p)?;
            Some(p)
        } else {
            None
        };
        let size = self.types.size(t);
        if size == 0 || matches!(self.types[t], Type::Vla(..)) {
            return Err(self.err("compound literal requires a complete object type"));
        }
        let align = cast.alignment.unwrap_or(0).max(self.types.align(t));
        let addr = if cast.thread {
            let header = super::decl::tls_header(align);
            let base = self.data(size.saturating_mul(2).saturating_add(header), align)? + header;
            self.tls.insert(base, (size, align));
            Global(base)
        } else if self.scopes.is_empty() || cast.persistent {
            Global(self.data(size, align)?)
        } else {
            Addr(self.aligned_slot(size, align)?)
        };
        let object = if let Some(p) = pending {
            p.resolve(self, addr, size)
        } else {
            self.f.ops.extend([addr, Clear(size)]);
            if cast.frozen {
                Some(self.initialize_const(t, addr)?)
            } else {
                self.initialize(t, addr)?;
                None
            }
        };
        if hoist {
            core::mem::swap(&mut self.f, &mut self.init);
        } else if let Global(base) = addr {
            // File-scope compound literals are themselves initialized
            // once. Taking their address must not read the object.
            self.literal_initializers
                .insert(base, self.f.ops.len() - start);
        }
        self.emit(addr);
        if cast.thread {
            self.emit(ThreadLocal);
        }
        Ok(Expr {
            qualifiers,
            register: cast.register,
            frozen: object.map(|object| Frozen {
                object,
                offset: 0,
                start,
            }),
            ..place(t)
        })
    }
    fn unary(&mut self, op: &str, e: Expr) -> Result<Expr> {
        match op {
            "++" | "--" => self.update(e, op == "++", false),
            "&" => {
                if e.register {
                    return Err(self.err("cannot take address of register object"));
                }
                if !e.lvalue() || e.bits.is_some() {
                    return Err(self.err("cannot take address"));
                }
                Ok(val(self.types.pointer(e.ty, e.qualifiers)))
            }
            "*" => {
                let t = self.load(e)?;
                let ty = self
                    .types
                    .element(t)
                    .ok_or_else(|| self.err("dereference needs a pointer"))?;
                Ok(Expr {
                    qualifiers: self.types.pointee_qualifiers(t),
                    ..place(ty)
                })
            }

            _ => {
                let ty = promote(e.arithmetic_type(self.load(e)?));
                if complex(ty) {
                    if op == "~" {
                        return Err(self.err("integer required"));
                    }
                    if op == "-" {
                        self.negate_complex(ty)?;
                    }
                    return Ok(val(ty));
                }
                if wide(ty) {
                    if op != "+" {
                        self.emit(Kst(0));
                        self.wide_eval(ty, if op == "-" { 10 } else { 11 })?;
                    }
                    return Ok(val(ty));
                }
                if ty > LDOUBLE && precision(ty).is_none() || ty == VOID {
                    return Err(self.err("invalid unary operand"));
                }
                let k = self.types.kind(ty);
                if op == "-" {
                    if k.real() {
                        self.f.ops.extend([Kst(k.sign_mask()), Bin(B::Xor, K::L)]);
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
                self.narrow(ty);
                Ok(val(ty))
            }
        }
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
                e.qualifiers = self.types.pointee_qualifiers(ptr);
            } else if self.eat("(") {
                e = self.invoke(e, None, false)?;
            } else if self.s() == "." || self.s() == "->" {
                let arrow = self.eat("->");
                let form = if arrow || e.lvalue() {
                    Form::Ordinary
                } else {
                    Form::TemporaryMember
                };
                let record = if arrow {
                    e.register = false;
                    e.frozen = None;
                    let ty = self.load(e)?;
                    e.qualifiers = self.types.pointee_qualifiers(ty);
                    self.types
                        .element(ty)
                        .ok_or_else(|| self.err("expected pointer"))?
                } else {
                    self.i += 1;
                    e.ty
                };
                let at = self.at();
                let name = self.id()?;
                let (_, f) = self
                    .types
                    .member(record, &name)
                    .ok_or_else(|| self.err("unknown field"))?;
                if let Some(src) = e.frozen
                    && !self.initialized_member(src, record, &name)
                {
                    // Reading another union member requires the object representation.
                    // It cannot participate in a constant expression.
                    e.frozen = None;
                }
                self.deprecated(at, &name, f.deprecated);
                let offset = f.offset;
                e = Expr {
                    start: 0,
                    form,
                    register: e.register,
                    must_use: 0,
                    call_at: 0,
                    ty: f.ty,
                    place: true,
                    bits: f.bits,
                    qualifiers: e.qualifiers | f.qualifiers,
                    frozen: e.frozen.map(|mut src| {
                        src.offset += offset;
                        src
                    }),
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
    fn invoke(&mut self, e: Expr, qualifier: Option<usize>, generic: bool) -> Result<Expr> {
        let ty = self.load(e)?;
        let func = self.types.element(ty).unwrap_or(ty);
        let Type::Function {
            mut ret,
            params,
            varargs,
            property,
        } = self.types[func].to_owned()
        else {
            return Err(self.err("not callable"));
        };
        let callee = self.i.saturating_sub(2);
        let at = self.ts[callee].at;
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
                    } else if b"dioubBxXaAfFeEgGcspn".contains(&c) {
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
                if qualifier == Some(argc)
                    && self.types.pointee_qualifiers(got).readonly()
                    && let Type::Ptr(t, _) = self.types[ret]
                {
                    ret = self.types.pointer(t, Qualifiers::CONST);
                }
                if let Some(p) = params.get(argc) {
                    let got = self.assignment_source(arg, got, p.ty);
                    self.convert(got, p.ty)?;
                } else if !varargs {
                    return Err(self.err("too many arguments"));
                } else {
                    self.convert(
                        got,
                        if got == FLOAT {
                            DOUBLE
                        } else {
                            promote(arg.arithmetic_type(got))
                        },
                    )?;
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
        if self.types.indirect(ret) {
            let offset = self.aligned_slot(self.types.size(ret), self.types.align(ret))?;
            self.emit(Addr(offset));
            argc += 1;
        }
        let argc = u32::try_from(argc).map_err(|_| self.err("too many arguments"))?;
        let scalar_integer = |t| integral(t) && !wide(t);
        // Only scalar integer calls are candidates. Pointer parameters
        // may update their targets, and floating operations can raise flags.
        let property = if property != Property::Ordinary
            && !varargs
            && scalar_integer(ret)
            && params.iter().all(|p| scalar_integer(p.ty))
        {
            property
        } else {
            Property::Ordinary
        };
        self.emit_call(
            direct.map_or(
                Call(argc, property, !varargs && !self.types.indirect(ret)),
                |id| Direct(id, argc, property),
            ),
            callee,
            generic,
        )?;
        let mut result = val(ret);
        if !self.marks.notes.is_empty() {
            result.call_at = at as u32;
            result.must_use = direct
                .and_then(|id| self.marks.functions.get(&id))
                .map_or(0, |a| a.nodiscard);
            if result.must_use == 0 {
                result.must_use = self.marks.types.get(&ret).map_or(0, |a| a.nodiscard);
            }
        }
        Ok(result)
    }
    // Lower type-generic library calls after evaluating each operand once.
    fn generic_library(&mut self, name: &str) -> Result<Expr> {
        let Some(Symbol {
            loc: Loc::Function(id),
            ..
        }) = self.lookup(if name == "__rcc_bitop" {
            "__rcc_bits"
        } else {
            name
        })
        else {
            return Err(self.err("missing runtime function"));
        };
        self.need("(")?;
        let first = self.expr(1)?;
        let t = self.load(first)?;
        self.need(",")?;
        if name == "__rcc_bitop" {
            if !integral(t) || underlying(t) == BOOL || !self.types.kind(t).unsigned() {
                return Err(self.err("expected unsigned integer"));
            }
            let width = precision(t).unwrap_or(self.types.size(t) * 8);
            let op = self.constant()?;
            self.need(")")?;
            if wide(t) {
                return self.wide_bitop(t, op);
            }
            self.f
                .ops
                .extend([Kst(width as i64), Kst(op), Op::direct(id, 3)]);
            return Ok(val(match op {
                10 => BOOL,
                12 | 13 => t,
                _ => UINT,
            }));
        }
        let Type::Ptr(dst, q) = self.types[t] else {
            return Err(self.err("expected writable integer pointer"));
        };
        if q.readonly() {
            return Err(self.err("expected writable integer pointer"));
        }
        self.f.volatile |= q.volatile();
        let mut flags = 0;
        for (flag, ty) in [(1, None), (2, None), (4, Some(dst))] {
            let arg = if let Some(ty) = ty {
                ty
            } else {
                let v = self.expr(1)?;
                let ty = self.load(v)?;
                self.need(",")?;
                ty
            };
            if !(SCHAR..=ULLONG).contains(&arg) {
                return Err(self.err("invalid checked integer operand"));
            }
            if !self.types.kind(arg).unsigned() {
                flags |= flag;
            }
        }
        let op = self.constant()?;
        self.need(")")?;
        self.f.ops.extend([
            Kst(flags),
            Kst((8 * self.types.size(dst)) as i64),
            Kst(op),
            Op::direct(id, 6),
        ]);
        Ok(val(BOOL))
    }
    fn atom(&mut self) -> Result<Expr> {
        // C23 search macros preserve the pointed-to qualification. Use the
        // already evaluated argument type before parameter conversions.
        if self.eat("__rcc_search") {
            self.need("(")?;
            let index = if self.eat("0") {
                0
            } else {
                self.need("1")?;
                1
            };
            self.need(",")?;
            let function = self.atom()?;
            self.need(",")?;
            return self.invoke(function, Some(index), false);
        }
        if self.eat("__rcc_tgmath") {
            let function = self.atom()?;
            self.need("(")?;
            return self.invoke(function, None, true);
        }
        if self.eat("_Generic") {
            self.need("(")?;
            let start = self.f.ops.len();
            let operand = self.expr(1)?;
            let got = self.load(operand)?;
            self.f.ops.truncate(start);
            let mut chosen = None;
            let mut fallback = None;
            let mut seen = Vec::new();
            while self.eat(",") {
                let default = self.eat("default");
                let matches = if default {
                    if fallback.is_some() {
                        return Err(self.err("duplicate default association"));
                    }
                    false
                } else {
                    let ty = self.type_name()?;
                    if ty == VOID
                        || self.types.function(ty)
                        || self.types.variable(ty)
                        || self.types.size(ty) == 0
                        || seen.iter().any(|&(other, q)| {
                            q == self.qualifiers && self.types.compatible(ty, other)
                        })
                    {
                        return Err(self.err("invalid or duplicate generic association"));
                    }
                    seen.push((ty, self.qualifiers));
                    self.qualifiers == Qualifiers::NONE && self.types.compatible(got, ty)
                };
                self.need(":")?;
                let value = self.expr(1)?;
                let code = self.f.ops.split_off(start);
                if default {
                    fallback = Some((value, code));
                } else if matches && chosen.replace((value, code)).is_some() {
                    return Err(self.err("multiple matching generic associations"));
                }
            }
            self.need(")")?;
            let (expr, ops) = chosen
                .or(fallback)
                .ok_or_else(|| self.err("no matching generic association"))?;
            self.f.ops.extend(ops);
            return Ok(expr);
        }
        if self.eat("(") {
            let e = self.expr(0)?;
            self.need(")")?;
            return Ok(e);
        }
        {
            if matches!(self.s(), "__rcc_snanf" | "__rcc_snan" | "__rcc_snanl") {
                let (ty, v) = match self.s() {
                    "__rcc_snanf" => (FLOAT, 0x7f800001),
                    "__rcc_snanl" => (LDOUBLE, 0x7ff0000000000001),
                    _ => (DOUBLE, 0x7ff0000000000001),
                };
                self.i += 1;
                self.emit(Kst(v));
                return Ok(val(ty));
            }
            if matches!(self.s(), "__rcc_inf" | "__rcc_nan") {
                let x = if self.s() == "__rcc_inf" {
                    f64::INFINITY
                } else {
                    f64::NAN
                };
                self.i += 1;
                self.emit(Kst(x.to_bits() as i64));
                return Ok(val(DOUBLE));
            }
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
        if self.s() == "__func__" && (!self.f.name.is_empty() || !self.init.name.is_empty()) {
            self.i += 1;
            let name = if self.f.name.is_empty() {
                &self.init.name
            } else {
                &self.f.name
            };
            let len = name.len() + 1;
            let addr = if let Some(n) = self.func_name {
                n
            } else {
                let mut bytes = name.as_bytes().to_vec();
                bytes.push(0);
                let n = self.module.data(&bytes);
                self.func_name = Some(n);
                n
            };
            self.emit(Global(addr));
            return Ok(Expr {
                qualifiers: Qualifiers::CONST,
                ..place(self.types.add(Type::Array(CHAR, len)))
            });
        }
        let token = self.s();
        if self.string_type().is_some() {
            let (elem, bytes) = self.string_data()?;
            let len = bytes.len() / self.types.size(elem);
            let offset = self.module.data(&bytes);
            self.emit(Global(offset));
            return Ok(place(self.types.add(Type::Array(elem, len))));
        }
        if let Some((prefix, _)) = token.split_once('\'')
            && matches!(prefix, "" | "L" | "u" | "U" | "u8")
        {
            let n = pp::character(token, self.at())?;
            let ty = match prefix {
                "u8" => UCHAR,
                "u" => USHORT,
                "U" => UINT,
                _ => INT,
            };
            self.i += 1;
            self.emit(Kst(n));
            return Ok(val(ty));
        }
        if token.starts_with('.') || token.as_bytes().first().is_some_and(u8::is_ascii_digit) {
            let suffix = token.trim_end_matches(['u', 'U']);
            let (ty, v) = if let Some(digits) = suffix
                .strip_suffix("wb")
                .or_else(|| suffix.strip_suffix("WB"))
            {
                let raw = digits.trim_end_matches(['u', 'U']);
                let unsigned = raw != digits || suffix != token;
                if token.len() - raw.len() != 2 + usize::from(unsigned) || raw.ends_with(['l', 'L'])
                {
                    return Err(self.err("invalid bit-precise suffix"));
                }
                let n =
                    Integer::literal(raw).ok_or_else(|| self.err("invalid bit-precise literal"))?;
                let width = n.bit_len().max(1) + usize::from(!unsigned);
                if width > MAX_PRECISION {
                    return Err(self.err("bit-precise literal too large"));
                }
                let ty = bit_type(width, unsigned);
                if width > 64 {
                    let base = self.big_data(n.resize(1, self.descriptor(ty)));
                    self.i += 1;
                    self.emit(Global(base));
                    return Ok(val(ty));
                }
                (ty, n.low())
            } else if let Some(v) = pp::number(token) {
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
                if !token.contains(['.', 'e', 'E', 'p', 'P']) {
                    return Err(self.err("invalid integer constant"));
                }
                let raw = token.strip_suffix(['F', 'f', 'L', 'l']).unwrap_or(token);
                let single = token.ends_with(['f', 'F']);
                let k = if single { K::F } else { K::D };
                let mode = self.fp.state.round.unwrap_or_default();
                let bits =
                    if let Some(hex) = raw.strip_prefix("0x").or_else(|| raw.strip_prefix("0X")) {
                        pp::hex_float(hex, k, mode)
                    } else {
                        crate::compiler::ir::float::decimal(k, raw, mode)
                    }
                    .ok_or_else(|| self.err("invalid number"))?;
                let ty = if single {
                    FLOAT
                } else if token.ends_with(['l', 'L']) {
                    LDOUBLE
                } else {
                    DOUBLE
                };
                (ty, bits)
            };
            self.i += 1;
            self.emit(Kst(v));
            let mut e = val(ty);
            if self.types.kind(ty).real() {
                e.form = Form::FloatLiteral;
            }
            return Ok(e);
        }
        let at = self.at();
        let name = self.id()?;
        if matches!(
            name.as_str(),
            "__rcc_cmplx" | "__rcc_cmplxf" | "__rcc_cmplxl" | "__rcc_imag" | "__rcc_real"
        ) {
            return self.complex_builtin(&name);
        }
        if self.runtime && name == "__rcc_sqrt" {
            self.need("(")?;
            let a = self.expr(1)?;
            let t = self.load(a)?;
            self.convert(t, DOUBLE)?;
            self.need(")")?;
            self.emit(SquareRoot);
            return Ok(val(DOUBLE));
        }
        if let Some(op) = name.strip_prefix("__rcc_atomic_") {
            return self.atomic_builtin(op);
        }
        if matches!(name.as_str(), "__rcc_bitop" | "__rcc_checked") {
            return self.generic_library(&name);
        }
        if self.runtime && name.starts_with("__rcc_bytes_") {
            let op = match &name[12..] {
                "copy" => Bytes::Copy,
                "move" => Bytes::Move,
                "fill" => Bytes::Fill,
                "compare" => Bytes::Compare,
                "find" => Bytes::Find,
                "length" => Bytes::Length,
                _ => return Err(self.err("unknown memory primitive")),
            };
            self.need("(")?;
            let first = self.expr(1)?;
            self.load(first)?;
            if op != Bytes::Length {
                self.need(",")?;
                let other = self.expr(1)?;
                self.load(other)?;
                self.need(",")?;
                let count = self.expr(1)?;
                let k = self.load(count)?;
                self.convert(k, ULONG)?;
            }
            self.need(")")?;
            self.emit(Memory(op));
            return Ok(val(match op {
                Bytes::Compare => INT,
                Bytes::Length => ULONG,
                _ => self.types.ptr(VOID),
            }));
        }
        if self.runtime && name == "__rcc_wide_table" {
            let bytes = include_bytes!(concat!(env!("OUT_DIR"), "/wide.bin"));
            let p = self.module.data(bytes);
            self.emit(Global(p));
            return Ok(val(self.types.pointer(UINT, Qualifiers::CONST)));
        }
        if self.runtime
            && matches!(
                name.as_str(),
                "__rcc_exp_grid"
                    | "__rcc_log_grid"
                    | "__rcc_atan_grid"
                    | "__rcc_trig_grid"
                    | "__rcc_erfc_grid"
                    | "__rcc_gamma_grid"
            )
        {
            let data: &[u8] = match name.as_str() {
                "__rcc_exp_grid" => include_bytes!(concat!(env!("OUT_DIR"), "/exp-grid.bin")),
                "__rcc_log_grid" => include_bytes!(concat!(env!("OUT_DIR"), "/log-grid.bin")),
                "__rcc_atan_grid" => include_bytes!(concat!(env!("OUT_DIR"), "/atan-grid.bin")),
                "__rcc_trig_grid" => include_bytes!(concat!(env!("OUT_DIR"), "/trig-grid.bin")),
                "__rcc_erfc_grid" => include_bytes!(concat!(env!("OUT_DIR"), "/erfc-grid.bin")),
                "__rcc_gamma_grid" => include_bytes!(concat!(env!("OUT_DIR"), "/gamma-grid.bin")),
                _ => unreachable!(),
            };
            let p = self.module.data(data);
            self.emit(Global(p));
            return Ok(val(self.types.pointer(DOUBLE, Qualifiers::CONST)));
        }
        if self.runtime && matches!(name.as_str(), "__rcc_power_table" | "__rcc_two_over_pi") {
            let bytes: &[u8] = if name == "__rcc_two_over_pi" {
                include_bytes!(concat!(env!("OUT_DIR"), "/invpi.bin"))
            } else {
                include_bytes!(concat!(env!("OUT_DIR"), "/powers.bin"))
            };
            let p = self.module.data(bytes);
            self.emit(Global(p));
            return Ok(val(self.types.pointer(ULONG, Qualifiers::CONST)));
        }
        if self.runtime && matches!(name.as_str(), "__rcc_mul_high" | "__rcc_leading_zeros") {
            self.need("(")?;
            let first = self.expr(1)?;
            let ty = self.load(first)?;
            self.convert(ty, ULONG)?;
            if name == "__rcc_leading_zeros" {
                self.need(")")?;
                self.emit(LeadingZeros);
                return Ok(val(INT));
            }
            self.need(",")?;
            let second = self.expr(1)?;
            let ty = self.load(second)?;
            self.convert(ty, ULONG)?;
            self.need(")")?;
            self.emit(Bin(B::MulHigh, K::UL));
            return Ok(val(ULONG));
        }
        if name == "__rcc_va_arg" {
            self.need("(")?;
            let slot = self.expr(1)?;
            self.load(slot)?;
            self.need(",")?;
            let ty = self.type_name()?;
            self.need(")")?;
            if self.types.indirect(ty) {
                self.emit(Load(K::UL));
            } else {
                self.emit(Load(self.types.kind(ty)));
            }
            return Ok(val(ty));
        }
        if name == "__rcc_va" {
            self.need("(")?;
            self.need(")")?;
            self.emit(Va);
            return Ok(val(self.types.ptr(CHAR)));
        }
        if name == "__rcc_offset" {
            self.need("(")?;
            let mut t = self.type_name()?;
            self.need(",")?;
            let mut offset = 0usize;
            loop {
                let n = self.id()?;
                let (_, field) = self
                    .types
                    .member(t, &n)
                    .ok_or_else(|| self.err("unknown field"))?;
                if field.bits.is_some() {
                    return Err(self.err("offsetof on bit-field"));
                }
                offset = offset
                    .checked_add(field.offset)
                    .ok_or_else(|| self.err("offset overflow"))?;
                t = field.ty;
                while self.eat("[") {
                    let Type::Array(elem, len) = self.types[t] else {
                        return Err(self.err("offsetof subscript requires array"));
                    };
                    let i = self.constant()?;
                    self.need("]")?;
                    if i < 0 || len != 0 && i as usize >= len {
                        return Err(self.err("offsetof index out of range"));
                    }
                    offset = (i as usize)
                        .checked_mul(self.types.size(elem))
                        .and_then(|n| offset.checked_add(n))
                        .ok_or_else(|| self.err("offset overflow"))?;
                    t = elem;
                }
                if !self.eat(".") {
                    break;
                }
            }
            self.need(")")?;
            self.emit(Kst(offset as i64));
            return Ok(val(ULONG));
        }
        if let Some(sys) = match name.as_str() {
            "__rcc_thread_id" if self.runtime => Some(Sys::Thread),
            "__rcc_parallel" if self.runtime => Some(Sys::Parallel),
            "__rcc_spawn" if self.runtime => Some(Sys::Spawn),
            "__rcc_scheduler" if self.runtime => Some(Sys::Scheduler),
            "__rcc_context" if self.runtime => Some(Sys::Context),
            "__rcc_yield" if self.runtime => Some(Sys::Yield),
            "__rcc_thread_exit" if self.runtime => Some(Sys::ThreadExit),
            "__rcc_wait_thread" if self.runtime => Some(Sys::WaitThread),
            "__rcc_resolution" if self.runtime => Some(Sys::Resolution),
            "__rcc_now" if self.runtime => Some(Sys::Now),
            "__rcc_sleep" if self.runtime => Some(Sys::Sleep),
            "__rcc_getfp" => Some(Sys::GetFp),
            "__rcc_setfp" => Some(Sys::SetFp),
            "__read" => Some(Sys::Read),
            "__write" => Some(Sys::Write),
            "__open" => Some(Sys::Open),
            "__close" => Some(Sys::Close),
            "__rcc_terminal" if self.runtime => Some(Sys::Terminal),
            "__seek" => Some(Sys::Seek),
            "__delete" => Some(Sys::Delete),
            "__rename" => Some(Sys::Rename),
            "__env" => Some(Sys::Env),
            "__clock" => Some(Sys::Clock),
            "__time" => Some(Sys::Time),
            "__exit" => Some(Sys::Exit),
            "__heap" => Some(Sys::Heap),
            "__rcc_heap_extent" if self.runtime => Some(Sys::HeapExtent),
            "__rcc_map" if self.runtime => Some(Sys::Map),
            "__rcc_unmap" if self.runtime => Some(Sys::Unmap),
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
                Sys::Context => 5,
                Sys::Spawn => 4,
                Sys::Restore
                | Sys::Rename
                | Sys::Terminal
                | Sys::WaitThread
                | Sys::Sleep
                | Sys::Unmap => 2,
                Sys::Thread | Sys::Parallel | Sys::ThreadExit | Sys::Yield => 0,
                Sys::GetFp
                | Sys::Argc
                | Sys::Argv
                | Sys::Clock
                | Sys::Env
                | Sys::Time
                | Sys::Heap => 0,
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
        self.use_name(at, &name);
        let sym = if let Some(s) = self.lookup(&name) {
            s
        } else {
            return Err(error(at, format!("undeclared variable '{name}'")));
        };
        self.inline_reference(&name, sym.loc, at);
        match sym.loc {
            Loc::Inferring => return Err(self.err("inferred name used in its own initializer")),
            Loc::Alias => return Err(self.err("type used as expression")),
            Loc::Dynamic(slot, alignment) => {
                self.emit(Local(slot, K::UL));
                if alignment > 8 {
                    let a = alignment as i32;
                    self.f.ops.extend([
                        Immediate(B::Add, K::UL, a - 1),
                        Immediate(B::And, K::UL, -a),
                    ]);
                }
            }
            Loc::Local(n) => self.emit(Addr(n)),
            Loc::Global(n) | Loc::Thread(n) => {
                if self
                    .globals
                    .names
                    .get(&name)
                    .is_some_and(|s| s.loc.address() == Some(n))
                {
                    self.external.entry(name).or_default().push(at);
                }
                self.emit(Global(n));
                if matches!(sym.loc, Loc::Thread(_)) {
                    self.emit(ThreadLocal);
                }
            }
            Loc::Frozen(addr, n) => {
                self.emit(addr);
                return Ok(Expr {
                    register: sym.register,
                    frozen: Some(Frozen {
                        object: n,
                        offset: 0,
                        start: self.f.ops.len() - 1,
                    }),
                    qualifiers: Qualifiers::CONST,
                    ..place(sym.ty)
                });
            }
            Loc::Constant(n) => {
                self.emit(Kst(n));
                return Ok(val(sym.ty));
            }
            Loc::Function(n) => self.emit(Func(n)),
        }
        Ok(Expr {
            register: sym.register,
            qualifiers: sym.qualifiers,
            ..place(sym.ty)
        })
    }
}
