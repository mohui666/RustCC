use super::*;
// Inferred objects and arrays of unknown size get their location only
// after their initializer has determined the type. Keep the generated
// operations in place so side effects, labels and constant expressions
// are processed exactly once. Temporary addresses cannot overlap slots.
pub(super) struct Pending {
    pub start: usize,
    pub object: Option<usize>,
    array: bool,
}
impl Pending {
    pub fn slot(&self) -> usize {
        usize::MAX - self.start
    }
    pub fn resolve(self, c: &mut Compiler, address: Op, size: usize) -> Option<usize> {
        let slot = self.slot();
        if self.array {
            c.f.ops[self.start + 1] = Clear(size);
        }
        for op in &mut c.f.ops[self.start..] {
            if matches!(*op,Addr(n) if n==slot) {
                *op = address;
            }
        }
        self.object
    }
}
impl Compiler {
    pub(super) fn pending(&mut self, array: bool, frozen: bool) -> Pending {
        let object = frozen.then(|| {
            self.constants.push(BTreeMap::new());
            self.constants.len() - 1
        });
        let p = Pending {
            start: self.f.ops.len(),
            object,
            array,
        };
        self.emit(Addr(p.slot()));
        if array {
            self.emit(Clear(0));
        }
        p
    }
    pub(super) fn infer_array(&mut self, ty: T, p: &Pending) -> Result<T> {
        let Type::Array(elem, 0) = self.types[ty] else {
            unreachable!()
        };
        if self.s() != "{" && self.string_type().is_none() {
            return Err(self.err("incomplete array requires a braced list or string"));
        }
        let outer = core::mem::replace(&mut self.constant_init, p.object);
        let count =
            self.nested(|c| c.initialize_inner(ty, Addr(p.slot()), 0, None, false, true))?;
        self.constant_init = outer;
        if count == 0 || count > MAX_OFFSET / self.types.size(elem).max(1) {
            return Err(self.err("invalid inferred array size"));
        }
        Ok(self.types.add(Type::Array(elem, count)))
    }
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
    fn designated(&mut self, mut ty: T, base: Op, mut off: usize, infer: bool) -> Result<usize> {
        let mut next = None;
        let mut bits = None;
        while matches!(self.s(), "[" | ".") {
            if self.eat("[") {
                let Type::Array(elem, n) = self.types[ty] else {
                    return Err(self.err("index designator requires an array"));
                };
                let index = self.constant()?;
                self.need("]")?;
                let bound = if infer && next.is_none() {
                    MAX_OFFSET / self.types.size(elem).max(1)
                } else {
                    n
                };
                if index < 0 || index as usize >= bound {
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
        self.nested(|c| c.initialize_inner(ty, base, off, bits, nested, false))
            .map(|_| ())
    }
    fn initialize_inner(
        &mut self,
        ty: T,
        base: Op,
        off: usize,
        bits: Option<Bits>,
        nested: bool,
        infer: bool,
    ) -> Result<usize> {
        let mut length = 0;
        // An initializer runs before publication of an atomic object.
        let ty = self.types.unqualified(ty);
        let start = self.i;
        let wrapped = self.eat("{");
        let string = if let Type::Array(elem, count) = self.types[ty]
            && let Some(kind) = self.string_type()
            && (matches!(elem, CHAR | SCHAR | UCHAR) || elem == kind)
        {
            Some((elem, count))
        } else {
            self.i = start;
            None
        };
        if let Some((elem, count)) = string {
            let (kind, bytes) = self.string_data()?;
            if wrapped {
                self.eat(",");
                self.need("}")?;
            }
            let width = self.types.size(kind);
            if elem != kind && !(matches!(elem, CHAR | SCHAR | UCHAR) && width == 1) {
                return Err(self.err("incompatible string initializer"));
            }
            length = if infer { bytes.len() / width } else { count };
            let n = length * width;
            if bytes.len() > n + width {
                return Err(self.err("string too long"));
            }
            let len = bytes.len().min(n);
            if let Some(id) = self.constant_init {
                for (i, unit) in bytes[..len].chunks_exact(width).enumerate() {
                    let mut raw = [0u8; 8];
                    raw[..width].copy_from_slice(unit);
                    let value = self.types.kind(kind).normalize(i64::from_le_bytes(raw));
                    if self.types.kind(kind).cast(value, self.types.kind(elem)) != value {
                        return Err(self.err("constexpr initializer is not exactly representable"));
                    }
                    if value != 0 {
                        self.constants[id].insert((off + i * width, 0), value);
                    }
                }
            }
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
                    i = self.designated(ty, base, off, infer)?;
                    length = length.max(i);
                    continue;
                }
                let (sub, delta, bit) = match &self.types[ty] {
                    Type::Array(elem, n)
                        if i < *n || infer && i < MAX_OFFSET / self.types.size(*elem).max(1) =>
                    {
                        (*elem, i * self.types.size(*elem), None)
                    }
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
                length = length.max(i);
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
                register: false,
                must_use: 0,
                call_at: 0,
                ty,
                place: true,
                bits,
                frozen: None,
                qualifiers: Qualifiers::NONE,
            })?;
            self.emit(Pop);
        }

        Ok(length)
    }
}
