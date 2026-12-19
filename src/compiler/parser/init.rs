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

// Keep sparse typed components. A block-scope constexpr object has
// automatic storage, but its value can initialize a static object long
// before there is a frame for the declaring function.
#[derive(Default)]
pub(super) struct Constants {
    parts: BTreeMap<(usize, u32), Part>,
    unions: BTreeMap<(usize, T), usize>,
}
#[derive(Clone, Copy)]
struct Part {
    ty: T,
    bits: Option<Bits>,
    value: i64,
}
impl Constants {
    pub(super) fn insert(&mut self, off: usize, ty: T, bits: Option<Bits>, value: i64) {
        self.parts
            .insert((off, bits.map_or(0, |b| b.shift)), Part { ty, bits, value });
    }
    pub(super) fn get(&self, key: (usize, u32)) -> Option<i64> {
        self.parts.get(&key).map(|part| part.value)
    }
    pub(super) fn word(&self, off: usize, shift: u32) -> i64 {
        self.get((off, shift)).unwrap_or(0)
    }
    fn erase(&mut self, off: usize, size: usize) {
        let range = off..off + size;
        if self.parts.range((off, 0)..(range.end, 0)).next().is_some() {
            self.parts.retain(|&(p, _), _| !range.contains(&p));
        }
    }
}

#[derive(Clone, Copy)]
struct Object {
    ty: T,
    off: usize,
    bits: Option<Bits>,
}

// Each pair remembers an aggregate and the next child after the one
// currently being filled. A designator restarts at the nearest brace.
// Without a new designator the list continues at the innermost sibling.
type Path = Vec<(Object, usize)>;
impl Compiler {
    pub(super) fn pending(&mut self, array: bool, frozen: bool) -> Pending {
        let object = frozen.then(|| {
            self.constants.push(Constants::default());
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
        let count = self.nested(|c| {
            c.initializer(
                Object {
                    ty,
                    off: 0,
                    bits: None,
                },
                Addr(p.slot()),
                true,
            )
        })?;
        self.constant_init = outer;
        if count == 0 || count > MAX_OFFSET / self.types.size(elem).max(1) {
            return Err(self.err("invalid inferred array size"));
        }
        Ok(self.types.add(Type::Array(elem, count)))
    }
    pub(super) fn initialize_const(&mut self, ty: T, base: Op) -> Result<usize> {
        let id = self.constants.len();
        self.constants.push(Constants::default());
        let outer = self.constant_init.replace(id);
        self.initialize(ty, base)?;
        self.constant_init = outer;
        Ok(id)
    }
    pub(super) fn initialized_member(&self, src: Frozen, mut ty: T, name: &str) -> bool {
        let mut off = src.offset;
        let values = &self.constants[src.object];
        while let Some((index, _)) = self.types.member(ty, name) {
            let Type::Record { fields, union, .. } = &self.types[ty] else {
                break;
            };
            if *union && values.unions.get(&(off, ty)).copied().unwrap_or(0) != index {
                return false;
            }
            let f = &fields[index];
            if !f.name.is_empty() {
                break;
            }
            off += f.offset;
            ty = f.ty;
        }
        true
    }
    pub(super) fn record_value(
        &mut self,
        start: usize,
        base: Op,
        off: usize,
        ty: T,
        rhs: Expr,
        id: Option<usize>,
    ) -> Result<()> {
        let src = rhs
            .frozen
            .ok_or_else(|| self.err("initializer is not a constant expression"))?;
        let size = self.types.size(ty);
        let range = (src.offset, 0)..(src.offset + size, 0);
        let parts: Vec<_> = self.constants[src.object]
            .parts
            .range(range)
            .map(|(&(p, _), &part)| (off + (p - src.offset), part))
            .collect();
        if let Some(id) = id {
            let unions: Vec<_> = self.constants[src.object]
                .unions
                .range((src.offset, 0)..(src.offset + size, 0))
                .map(|(&(p, t), &i)| ((off + (p - src.offset), t), i))
                .collect();
            let dest = &mut self.constants[id];
            dest.erase(off, size);
            dest.unions.extend(unions);
            for &(pos, part) in &parts {
                dest.insert(pos, part.ty, part.bits, part.value);
            }
        }
        if !self.f.name.is_empty() {
            self.store(place(ty))?;
            self.emit(Pop);
            return Ok(());
        }
        self.f.ops.truncate(start);
        self.emit(base);
        if off != 0 {
            self.emit(Offset(off as i64));
        }
        self.emit(Clear(size));
        for (pos, part) in parts {
            self.f.ops.extend([
                base,
                Offset(pos as i64),
                if wide(part.ty) {
                    Global(part.value as usize)
                } else {
                    Kst(part.value)
                },
            ]);
            let mut member = place(part.ty);
            member.bits = part.bits;
            self.store(member)?;
            self.emit(Pop);
        }
        Ok(())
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
    fn child(
        &mut self,
        path: &mut Path,
        parent: Object,
        index: usize,
        infer: bool,
    ) -> Result<Object> {
        let ty = parent.ty;
        let mut off = parent.off;
        let (ty, bits) = match &self.types[ty] {
            Type::Array(t, n) => {
                let size = self.types.size(*t);
                let limit = if infer && path.is_empty() {
                    MAX_OFFSET / size.max(1)
                } else {
                    *n
                };
                if index >= limit {
                    return Err(self.err("initializer index out of range"));
                }
                off += size * index;
                (*t, None)
            }
            Type::Record { fields, union, .. } => {
                let f = fields
                    .get(index)
                    .ok_or_else(|| self.err("excess initializer"))?;
                if *union && let Some(id) = self.constant_init {
                    let values = &mut self.constants[id];
                    if values
                        .unions
                        .insert((off, ty), index)
                        .is_some_and(|old| old != index)
                    {
                        values.erase(off, self.types.size(ty));
                    }
                }
                off += f.offset;
                (f.ty, f.bits)
            }
            _ if index == 0 => (ty, parent.bits),
            _ => return Err(self.err("excess initializer")),
        };
        path.push((parent, index + 1));
        Ok(Object {
            ty: self.types.unqualified(ty),
            off,
            bits,
        })
    }
    fn designated(&mut self, path: &mut Path, mut obj: Object, infer: bool) -> Result<Object> {
        path.clear();
        while matches!(self.s(), "[" | ".") {
            if self.eat("[") {
                if !matches!(self.types[obj.ty], Type::Array(..)) {
                    return Err(self.err("index designator requires an array"));
                }
                let index = self.constant()?;
                self.need("]")?;
                obj = self.child(path, obj, index as usize, infer)?;
            } else {
                self.need(".")?;
                let name = self.id()?;
                loop {
                    let (index, _) = self
                        .types
                        .member(obj.ty, &name)
                        .ok_or_else(|| self.err("unknown member designator"))?;
                    let anonymous = matches!(&self.types[obj.ty],Type::Record{fields,..} if fields[index].name.is_empty());
                    obj = self.child(path, obj, index, infer)?;
                    if !anonymous {
                        break;
                    }
                }
            }
        }
        self.need("=")?;
        Ok(obj)
    }
    pub(super) fn initialize(&mut self, ty: T, base: Op) -> Result<()> {
        let obj = Object {
            ty: self.types.unqualified(ty),
            off: 0,
            bits: None,
        };
        self.nested(|c| c.initializer(obj, base, false)).map(|_| ())
    }
    fn initializer(&mut self, obj: Object, base: Op, infer: bool) -> Result<usize> {
        if self.s() != "{" {
            if matches!(self.types[obj.ty], Type::Array(..)) && self.string_type().is_some() {
                return self.string_initializer(obj, base, infer);
            }
            self.value_initializer(obj, base, None)?;
            return Ok(0);
        }
        self.need("{")?;
        if matches!(self.types[obj.ty],Type::Array(t,_) if self.string_element(t)) {
            let length = self.string_initializer(obj, base, infer)?;
            self.eat(",");
            self.need("}")?;
            return Ok(length);
        }
        let mut path = Path::new();
        let mut length = 0;
        let mut covered = 0;
        while self.s() != "}" {
            if self.s().is_empty() {
                return Err(self.err("unterminated initializer"));
            }
            let mut dest = if matches!(self.s(), "[" | ".") {
                self.designated(&mut path, obj, infer)?
            } else if path.is_empty() {
                self.child(&mut path, obj, 0, infer)?
            } else {
                loop {
                    let Some((parent, index)) = path.pop() else {
                        return Err(self.err("excess initializer"));
                    };
                    if index < self.types.arity(parent.ty) || infer && path.is_empty() {
                        break self.child(&mut path, parent, index, infer)?;
                    }
                }
            };
            length = length.max(path[0].1);
            let size = self.types.size(dest.ty);
            let repeated = dest.off < covered;
            covered = covered.max(dest.off + size);
            if self.s() == "{" {
                // A repeated brace-enclosed subaggregate replaces the whole
                // earlier value, including the now-omitted members.
                if repeated
                    && (self.types.record(dest.ty)
                        || matches!(self.types[dest.ty], Type::Array(..)))
                {
                    self.f
                        .ops
                        .extend([base, Offset(dest.off as i64), Clear(size)]);
                    if let Some(id) = self.constant_init {
                        let values = &mut self.constants[id];
                        values.erase(dest.off, size);
                        values.unions.retain(|&(off, ty), _| {
                            !(dest.off..dest.off + size).contains(&off)
                                || path
                                    .iter()
                                    .any(|(parent, _)| parent.off == off && parent.ty == ty)
                        });
                    }
                }
                self.nested(|c| c.initializer(dest, base, false))?;
            } else {
                if self.string_type().is_some() {
                    while self.types.record(dest.ty)
                        || matches!(self.types[dest.ty],Type::Array(t,_) if !self.string_element(t))
                    {
                        dest = self.child(&mut path, dest, 0, false)?;
                    }
                }
                if matches!(self.types[dest.ty],Type::Array(t,_) if self.string_element(t)) {
                    self.string_initializer(dest, base, false)?;
                } else {
                    self.value_initializer(dest, base, Some(&mut path))?;
                }
            }
            if !self.eat(",") {
                break;
            }
        }
        self.need("}")?;
        Ok(length)
    }
    fn string_element(&self, t: T) -> bool {
        self.string_type()
            .is_some_and(|kind| matches!(t, CHAR | SCHAR | UCHAR) || t == kind)
    }
    fn string_initializer(&mut self, obj: Object, base: Op, infer: bool) -> Result<usize> {
        let Type::Array(elem, count) = self.types[obj.ty] else {
            unreachable!()
        };
        let off = obj.off;
        let (kind, bytes) = self.string_data()?;
        let width = self.types.size(kind);
        if elem != kind && !(matches!(elem, CHAR | SCHAR | UCHAR) && width == 1) {
            return Err(self.err("incompatible string initializer"));
        }
        let length = if infer { bytes.len() / width } else { count };
        let n = length * width;
        if bytes.len() > n + width {
            return Err(self.err("string too long"));
        }
        let len = bytes.len().min(n);
        if let Some(id) = self.constant_init {
            self.constants[id].erase(off, n);
            for (i, unit) in bytes[..len].chunks_exact(width).enumerate() {
                let mut raw = [0u8; 8];
                raw[..width].copy_from_slice(unit);
                let value = self.types.kind(kind).normalize(i64::from_le_bytes(raw));
                if self.types.kind(kind).cast(value, self.types.kind(elem)) != value {
                    return Err(self.err("constexpr initializer is not exactly representable"));
                }
                if value != 0 {
                    self.constants[id].insert(off + i * width, elem, None, value);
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
        Ok(length)
    }
    fn value_initializer(
        &mut self,
        mut obj: Object,
        base: Op,
        path: Option<&mut Path>,
    ) -> Result<()> {
        let start = self.f.ops.len();
        self.f.ops.extend([base, Offset(obj.off as i64)]);
        let mark = self.f.ops.len();
        let outer = self.constant_init.take();
        let rhs = self.expr(1)?;
        let actual = self.load(rhs)?;
        self.constant_init = outer;
        // A compatible structure or union expression consumes one whole
        // subobject. Otherwise apply brace elision, without evaluating the
        // initializer a second time to find its type.
        if let Some(path) = path {
            while matches!(self.types[obj.ty], Type::Array(..))
                || self.types.record(obj.ty) && !self.types.compatible(actual, obj.ty)
            {
                obj = self.child(path, obj, 0, false)?;
            }
            self.f.ops[mark - 1] = Offset(obj.off as i64);
        }
        let Object { ty, off, bits } = obj;
        let actual = self.assignment_source(rhs, actual, ty);
        if self.types.record(ty) && (outer.is_some() || self.f.name.is_empty()) {
            self.convert(actual, ty)?;
            return self.record_value(start, base, off, ty, rhs, outer);
        }
        if let Some(id) = outer {
            if complex(ty) {
                self.const_complex(mark, actual, ty, id, off)?;
            } else {
                let value = self.const_scalar(mark, actual, ty, bits)?;
                self.constants[id].insert(off, ty, bits, value);
                self.emit(if wide(ty) {
                    Global(value as usize)
                } else {
                    Kst(value)
                });
            }
        } else {
            self.static_value(mark, actual)?;
            self.convert(actual, ty)?;
            if self.f.name.is_empty() && self.fp.state.round.is_some() && self.types.kind(ty).real()
            {
                let number = self.fold(mark)?;
                self.emit(Kst(number));
            }
        }
        let mut dest = place(ty);
        dest.bits = bits;
        self.store(dest)?;
        self.emit(Pop);
        Ok(())
    }
}
