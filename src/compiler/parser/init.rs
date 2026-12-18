use super::*;
impl Compiler {
    pub(super) fn initialize_const(&mut self, ty: T, base: Op) -> Result<usize> {
        let id = self.constants.len();
        self.constants.push(BTreeMap::new());
        let outer = self.constant_init.replace(id);
        self.initialize(ty, base, 0, None, false)?;
        self.constant_init = outer;
        Ok(id)
    }
    pub(super) fn constant_members(
        &self,
        src: Frozen,
        off: usize,
        ty: T,
    ) -> BTreeMap<(usize, u32), i64> {
        let mut values = BTreeMap::new();
        for (&(pos, shift), &value) in &self.constants[src.object] {
            if pos >= src.offset && pos - src.offset < self.types.size(ty) {
                values.insert((pos - src.offset + off, shift), value);
            }
        }
        values
    }
    pub(super) fn const_scalar(
        &mut self,
        mark: usize,
        src: T,
        ty: T,
        bits: Option<Bits>,
    ) -> Result<i64> {
        if wide(src) || wide(ty) {
            return self.const_integer(mark, src, ty, bits);
        }
        let n = self.fold(mark)?;
        let from = self.types.kind(src);
        let to = self.types.kind(ty);
        let exact = if integral(ty) && integral(src) {
            let value = if from.unsigned() {
                n as u64 as i128
            } else {
                n as i128
            };
            let width = if underlying(ty) == BOOL {
                1
            } else {
                bits.map(|b| b.width as usize)
                    .or_else(|| precision(ty))
                    .unwrap_or(to.size() * 8)
            };
            let limit = 1i128 << (width - usize::from(!to.unsigned()));
            (if to.unsigned() { 0 } else { -limit }) <= value && value < limit
        } else if to.real() && (from.real() || integral(src)) {
            let converted = from.cast(n, to);
            if from.real() {
                to.cast(converted, from) == n
            } else {
                let magnitude = if from.unsigned() {
                    n as u64
                } else {
                    n.unsigned_abs()
                };
                let precision = if to == K::F { 24 } else { 53 };
                magnitude == 0
                    || 64 - magnitude.leading_zeros() - magnitude.trailing_zeros() <= precision
            }
        } else {
            (matches!(self.types[ty], Type::Ptr(..)) || ty == NULLPTR) && n == 0 && !from.real()
        };
        if !exact {
            return Err(self.err("constexpr initializer is not exactly representable"));
        }
        self.emit(Kst(n));
        self.convert(src, ty)?;
        self.fold(mark)
    }
    fn designated(&mut self, mut ty: T, base: Op, mut off: usize) -> Result<usize> {
        let mut next = None;
        let mut bits = None;
        while matches!(self.s(), "[" | ".") {
            if self.eat("[") {
                let Type::Array(elem, n) = self.types[ty] else {
                    return Err(self.err("index designator requires an array"));
                };
                let index = self.constant()?;
                self.need("]")?;
                if index < 0 || index as usize >= n {
                    return Err(self.err("initializer index out of range"));
                }
                off += index as usize * self.types.size(elem);
                next.get_or_insert(index as usize + 1);
                bits = None;
                ty = elem;
            } else {
                self.need(".")?;
                let name = self.id()?;
                let (index, f) = self
                    .types
                    .member(ty, &name)
                    .ok_or_else(|| self.err("unknown member designator"))?;
                next.get_or_insert(index + 1);
                off += f.offset;
                bits = f.bits;
                ty = f.ty;
            }
        }
        self.need("=")?;
        self.initialize(ty, base, off, bits, true)?;
        next.ok_or_else(|| self.err("missing designator"))
    }
    pub(super) fn initialize(
        &mut self,
        ty: T,
        base: Op,
        off: usize,
        bits: Option<Bits>,
        nested: bool,
    ) -> Result<()> {
        self.nested(|c| c.initialize_inner(ty, base, off, bits, nested))
    }
    fn initialize_inner(
        &mut self,
        ty: T,
        base: Op,
        off: usize,
        bits: Option<Bits>,
        nested: bool,
    ) -> Result<()> {
        // An initializer runs before publication of an atomic object.
        let ty = self.types.unqualified(ty);
        if let Type::Array(elem, count) = self.types[ty]
            && self.string_type().is_some()
        {
            let (kind, bytes) = self.string_data()?;
            let width = self.types.size(kind);
            if elem != kind && !(matches!(elem, CHAR | SCHAR | UCHAR) && width == 1) {
                return Err(self.err("incompatible string initializer"));
            }
            let n = count * width;
            if bytes.len() > n + width {
                return Err(self.err("string too long"));
            }
            let len = bytes.len().min(n);
            let src = self.module.data(&bytes);
            self.f.ops.extend([
                base,
                Offset(off as i64),
                Clear(n),
                base,
                Offset(off as i64),
                Global(src),
                Copy(len),
                Pop,
            ]);
        } else if self.s() == "{"
            || nested && matches!(self.types[ty], Type::Record { .. } | Type::Array(..))
        {
            let braces = self.eat("{");
            let mut i = 0;
            while self.s() != "}" {
                if self.s().is_empty() {
                    return Err(self.err("unterminated initializer"));
                }
                if !braces && i >= self.types.arity(ty) {
                    break;
                }
                if i > 0 {
                    self.need(",")?;
                    if self.s() == "}" {
                        break;
                    }
                }
                if braces && matches!(self.s(), "[" | ".") {
                    i = self.designated(ty, base, off)?;
                    continue;
                }
                let (sub, delta, bit) = match &self.types[ty] {
                    Type::Array(elem, n) if i < *n => (*elem, i * self.types.size(*elem), None),
                    Type::Record { fields, union, .. }
                        if i < fields.len() && (!*union || i == 0) =>
                    {
                        let f = &fields[i];
                        (f.ty, f.offset, f.bits)
                    }
                    Type::Scalar(_)
                    | Type::Enumeration { .. }
                    | Type::Complex(_)
                    | Type::Ptr(..)
                        if i == 0 =>
                    {
                        (ty, 0, bits)
                    }
                    _ => return Err(self.err("excess initializer")),
                };
                self.initialize(sub, base, off + delta, bit, true)?;
                i += 1;
            }
            if braces {
                self.need("}")?;
            }
        } else {
            self.f.ops.extend([base, Offset(off as i64)]);
            let mark = self.f.ops.len();
            let rhs = self.expr(1)?;
            let actual = self.load(rhs)?;
            if let Some(id) = self.constant_init {
                if complex(ty) {
                    self.const_complex(mark, actual, ty, id, off)?;
                } else if self.types.record(ty) {
                    let src = rhs
                        .frozen
                        .ok_or_else(|| self.err("not a constant expression"))?;
                    self.convert(actual, ty)?;
                    let values = self.constant_members(src, off, ty);
                    self.constants[id].extend(values);
                } else {
                    let value = self.const_scalar(mark, actual, ty, bits)?;
                    self.constants[id].insert((off, bits.map_or(0, |b| b.shift)), value);
                    self.emit(if wide(ty) {
                        Global(value as usize)
                    } else {
                        Kst(value)
                    });
                }
            } else {
                self.convert(actual, ty)?;
            }
            self.store(Expr {
                must_use: 0,
                call_at: 0,
                ty,
                place: true,
                bits,
                frozen: None,
                readonly: false,
            })?;
            self.emit(Pop);
        }

        Ok(())
    }
}
