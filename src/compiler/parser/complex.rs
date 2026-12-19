//! Complex expressions use the record calling convention, but keep
//! arithmetic conversions, scalar truth and the two component types.
use super::*;
impl Compiler {
    pub(super) fn pair(&mut self, ty: T) -> Result<()> {
        let k = self.types.kind(component(ty));
        let slot = self.slot(2 * k.size())?;
        self.emit(Pair(k, slot));
        Ok(())
    }
    fn split_pair(&mut self, ty: T) {
        let k = self.types.kind(component(ty));
        self.f
            .ops
            .extend([Dup, Load(k), Swap, Offset(k.size() as i64), Load(k)]);
    }
    pub(super) fn convert_complex(&mut self, from: T, to: T) -> Result<()> {
        if !arithmetic(from) || !arithmetic(to) {
            return Err(self.err("invalid complex conversion"));
        }
        if !complex(from) {
            self.convert(from, component(to))?;
            self.emit(Kst(0));
        } else if underlying(to) == BOOL {
            self.split_pair(from);
            let k = self.types.kind(component(from));
            self.f.ops.extend([
                Kst(0),
                Bin(B::Ne, k),
                Swap,
                Kst(0),
                Bin(B::Ne, k),
                Bin(B::Or, K::I),
            ]);
            return Ok(());
        } else if !complex(to) {
            self.emit(Load(self.types.kind(component(from))));
            return self.convert(component(from), to);
        } else if self.types.size(from) == self.types.size(to) {
            return Ok(());
        } else {
            self.split_pair(from);
            let cast = Cast(
                self.types.kind(component(from)),
                self.types.kind(component(to)),
            );
            self.f.ops.extend([cast, Swap, cast, Swap]);
        }
        self.pair(to)
    }
    pub(super) fn negate_complex(&mut self, ty: T) -> Result<()> {
        self.split_pair(ty);
        let k = self.types.kind(component(ty));
        self.f.ops.extend([
            Kst(k.sign_mask()),
            Bin(B::Xor, K::L),
            Swap,
            Kst(k.sign_mask()),
            Bin(B::Xor, K::L),
            Swap,
        ]);
        self.pair(ty)
    }
    pub(super) fn complex_builtin(&mut self, name: &str) -> Result<Expr> {
        self.need("(")?;
        let arg = self.expr(1)?;
        let from = self.load(arg)?;
        let ty = match name {
            "__rcc_cmplxf" => CFLOAT,
            "__rcc_cmplxl" => CLDOUBLE,
            "__rcc_cmplx" => CDOUBLE,
            _ => {
                let Type::Complex(t) = self.types[from] else {
                    return Err(self.err("expected a complex operand"));
                };
                self.need(")")?;
                let k = self.types.kind(t);
                if name == "__rcc_imag" {
                    self.emit(Offset(k.size() as i64));
                }
                self.emit(Load(k));
                return Ok(val(t));
            }
        };
        if !arithmetic(from) || complex(from) {
            return Err(self.err("expected a real component"));
        }
        self.convert(from, component(ty))?;
        self.need(",")?;
        let arg = self.expr(1)?;
        let from = self.load(arg)?;
        if !arithmetic(from) || complex(from) {
            return Err(self.err("expected a real component"));
        }
        self.convert(from, component(ty))?;
        self.need(")")?;
        self.pair(ty)?;
        Ok(val(ty))
    }
    fn part(&mut self, slot: usize, t: T, imag: bool, real: T) -> Result<()> {
        if !complex(t) && imag {
            self.emit(Kst(0));
            return Ok(());
        }
        self.emit(Local(slot, K::UL));
        if complex(t) {
            let k = self.types.kind(component(t));
            if imag {
                self.emit(Offset(k.size() as i64));
            }
            self.emit(Load(k));
        }
        self.convert(component(t), real)
    }
    pub(super) fn complex_binary(&mut self, a: T, b: T, op: B) -> Result<T> {
        if !arithmetic(a)
            || !arithmetic(b)
            || !matches!(op, B::Add | B::Sub | B::Mul | B::Div | B::Eq | B::Ne)
        {
            return Err(self.err("invalid complex operands"));
        }
        let ty = common(a, b);
        let real = component(ty);
        let k = self.types.kind(real);
        let right = self.save_word()?;
        let left = self.save_word()?;
        if complex(b) && (op == B::Div || op == B::Mul && complex(a)) {
            // Scaled arithmetic handles overflow, underflow, infinities and
            // signed zero in one runtime implementation for all precisions.
            let name = if op == B::Div {
                "__rcc_cquot"
            } else {
                "__rcc_cprod"
            };
            let Some(Symbol {
                loc: Loc::Function(id),
                ..
            }) = self.lookup(name)
            else {
                return Err(self.err("missing complex runtime"));
            };
            for (slot, t) in [(left, a), (right, b)] {
                for imag in [false, true] {
                    self.part(slot, t, imag, real)?;
                    self.convert(real, DOUBLE)?;
                }
            }
            let out = self.slot(16)?;
            self.f.ops.extend([Addr(out), Op::direct(id, 5)]);
            self.convert(CDOUBLE, ty)?;
            return Ok(ty);
        }
        for imag in [false, true] {
            if imag && matches!(op, B::Add | B::Sub) && (!complex(a) || !complex(b)) {
                // A real operand contributes no imaginary addition. Keep
                // the sign of a zero imaginary component unchanged.
                if complex(a) {
                    self.part(left, a, true, real)?;
                } else {
                    self.part(right, b, true, real)?;
                    if op == B::Sub {
                        self.f.ops.extend([Kst(k.sign_mask()), Bin(B::Xor, K::L)]);
                    }
                }
            } else {
                let scale = matches!(op, B::Mul | B::Div);
                self.part(left, a, imag && (!scale || complex(a)), real)?;
                self.part(right, b, imag && (!scale || complex(b)), real)?;
                self.emit(Bin(op, k));
            }
        }
        if op.comparison() {
            self.emit(Bin(if op == B::Eq { B::And } else { B::Or }, K::I));
            return Ok(INT);
        }
        self.pair(ty)?;
        Ok(ty)
    }
}
