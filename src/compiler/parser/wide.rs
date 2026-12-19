//! Precision and signedness travel with the operation. A wide expression
//! is an address in the same private ABI used for other indirect values.
//! Every result lives in the caller's frame, including postfix snapshots.
use super::*;

impl Compiler {
    pub(super) fn descriptor(&self, ty: T) -> i64 {
        let k = self.types.kind(ty);
        if k.real() {
            return 0;
        }
        let n = precision(ty).unwrap_or(k.size() * 8) as i64;
        if k.unsigned() { n } else { -n }
    }
    fn wide_call(&mut self, name: &str, n: u32, out: Option<T>) -> Result<()> {
        if self.try_wide(name, n as usize, out.is_some()) {
            return Ok(());
        }
        let Some(Symbol {
            loc: Loc::Function(id),
            ..
        }) = self.lookup(name)
        else {
            return Err(self.err(&format!("missing integer runtime {name}")));
        };
        if let Some(ty) = out {
            let slot = self.slot(self.types.size(ty))?;
            self.emit(Addr(slot));
        }
        self.emit(Op::direct(id, n + u32::from(out.is_some())));
        Ok(())
    }
    pub(super) fn wide_convert(&mut self, from: T, to: T) -> Result<()> {
        let (a, b) = (self.types.kind(from), self.types.kind(to));
        if wide(to) {
            if integral(from)
                && !wide(from)
                && !matches!(self.f.ops.last(), Some(Kst(_)))
                && let Some((start, n)) = self.constant_word(self.f.ops.len())
            {
                self.f.ops.truncate(start);
                self.emit(Kst(n));
            }
            if a == K::F {
                self.emit(Cast(K::F, K::D));
            }
            self.f
                .ops
                .extend([Kst(self.descriptor(from)), Kst(self.descriptor(to))]);
            self.wide_call("__rcc_wide_cast", 3, Some(to))
        } else if underlying(to) == BOOL {
            self.emit(Kst(self.descriptor(from)));
            self.wide_call("__rcc_wide_truth", 2, None)
        } else if b.real() {
            self.f.ops.extend([
                Kst(self.descriptor(from)),
                Kst(if b == K::F { 24 } else { 53 }),
            ]);
            self.wide_call("__rcc_wide_float", 3, None)
        } else {
            if let Some(Global(key)) = self.f.ops.last()
                && let Some(x) = self.wide_literals.get(key)
            {
                *self.f.ops.last_mut().unwrap() = Kst(x.low());
            } else {
                self.emit(Load(K::UL));
            }
            if b != K::UL {
                self.emit(Cast(K::UL, b));
            }
            self.narrow(to);
            Ok(())
        }
    }
    pub(super) fn wide_load(&mut self, e: Expr) -> Result<T> {
        if let Some(frozen) = e.frozen {
            let key = (frozen.offset, e.bits.map_or(0, |b| b.shift));
            self.f.ops.truncate(frozen.start);
            if let Some(base) = self.constants[frozen.object].get(key) {
                self.emit(Global(base as usize));
            } else {
                self.emit(Kst(0));
                self.wide_convert(INT, e.ty)?;
            }
        } else if let Some(b) = e.bits {
            self.f.ops.extend([
                Kst(self.descriptor(e.ty)),
                Kst(b.shift as i64),
                Kst(b.width as i64),
            ]);
            self.wide_call("__rcc_wide_field", 4, Some(e.ty))?;
        } else if e.place {
            // Read the object once, ignoring unused padding. The snapshot
            // also keeps the old value stable through an update.
            self.wide_convert(e.ty, e.ty)?;
        }
        Ok(e.ty)
    }
    pub(super) fn wide_store(&mut self, ty: T, b: Bits) -> Result<()> {
        self.f.ops.extend([
            Kst(self.descriptor(ty)),
            Kst(b.shift as i64),
            Kst(b.width as i64),
        ]);
        self.wide_call("__rcc_wide_store", 5, Some(ty))
    }
    pub(super) fn wide_eval(&mut self, ty: T, code: i64) -> Result<()> {
        self.f.ops.extend([Kst(self.descriptor(ty)), Kst(code)]);
        self.wide_call("__rcc_wide_eval", 4, Some(ty))
    }
    pub(super) fn wide_compare(&mut self, ty: T, op: B) -> Result<()> {
        self.emit(Kst(self.descriptor(ty)));
        self.wide_call("__rcc_wide_cmp", 3, None)?;
        self.f.ops.extend([Kst(0), Bin(op, K::I)]);
        Ok(())
    }
    pub(super) fn wide_binary(&mut self, a: T, b: T, ty: T, op: B, mark: usize) -> Result<T> {
        let shift = matches!(op, B::Shl | B::Shr);
        self.convert(b, if shift { ULONG } else { ty })?;
        if a != ty {
            let rhs = self.f.ops.split_off(mark);
            self.convert(a, ty)?;
            self.f.ops.extend(rhs);
        }
        if !wide(ty) {
            self.emit(Bin(op, self.types.kind(ty)));
            if !op.comparison() {
                self.narrow(ty);
            }
        } else if op.comparison() {
            self.wide_compare(ty, op)?;
        } else {
            let code = match op {
                B::Add => 0,
                B::Sub => 1,
                B::Mul => 2,
                B::Div => 3,
                B::Rem => 4,
                B::And => 5,
                B::Or => 6,
                B::Xor => 7,
                B::Shl => 8,
                B::Shr => 9,
                _ => return Err(self.err("invalid bit-precise operation")),
            };
            self.wide_eval(ty, code)?;
        }
        Ok(if op.comparison() { INT } else { ty })
    }
    pub(super) fn wide_bitop(&mut self, ty: T, op: i64) -> Result<Expr> {
        let output = matches!(op, 12 | 13).then_some(ty);
        self.f.ops.extend([Kst(self.descriptor(ty)), Kst(op)]);
        if output.is_none() {
            self.emit(Kst(0));
        }
        self.wide_call(
            "__rcc_wide_bits_op",
            if output.is_some() { 3 } else { 4 },
            output,
        )?;
        Ok(val(output.unwrap_or(if op == 10 { BOOL } else { UINT })))
    }
}
