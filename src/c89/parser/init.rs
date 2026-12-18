use super::*;
impl Compiler {
    fn designated(&mut self, mut ty: T, base: Op, mut off: usize) -> Result<usize> {
        self.feature(Feature::Designator)?;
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
                let Type::Record { fields, .. } = &self.types[ty] else {
                    return Err(self.err("member designator requires a record"));
                };
                let (index, f) = fields
                    .iter()
                    .enumerate()
                    .find(|(_, f)| f.name == name)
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
        self.enter()?;
        if let Type::Array(CHAR | UCHAR, n) = self.types[ty]
            && self.s().starts_with('"')
        {
            let bytes = self.literal()?;
            if bytes.len() > n + 1 {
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
            if braces && self.s() == "}" {
                self.feature(Feature::EmptyInitializer)?;
            }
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
                    Type::Scalar(_) | Type::Ptr(..) if i == 0 => (ty, 0, bits),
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
            let rhs = self.expr(1)?;
            let actual = self.load(rhs)?;
            self.convert(actual, ty)?;
            self.store(Expr {
                ty,
                place: true,
                bits,
            })?;
            self.emit(Pop);
        }
        self.depth -= 1;
        Ok(())
    }
}
