//! Lower C atomic expressions after type checking. All supported memory
//! orders are strengthened to sequential consistency on x86-64.
use super::*;

impl Compiler {
    pub(super) fn save_word(&mut self) -> Result<usize> {
        let slot = self.slot(8)?;
        self.f.ops.extend([Addr(slot), Swap, Store(K::UL), Pop]);
        Ok(slot)
    }
    pub(super) fn atomic_load(&mut self, ty: T) -> Result<()> {
        if self.types.indirect(ty) {
            let n = self.types.size(ty);
            let tmp = self.slot(n)?;
            self.f
                .ops
                .extend([Addr(tmp), Swap, Atomic(A::Lock), Copy(n), Atomic(A::Unlock)]);
        } else {
            self.emit(Atomic(A::Load(self.types.kind(ty))));
        }
        Ok(())
    }
    pub(super) fn atomic_write(&mut self, ty: T, exchange: bool) -> Result<()> {
        if !self.types.indirect(ty) {
            let k = self.types.kind(ty);
            self.emit(Atomic(if exchange {
                A::Exchange(k)
            } else {
                A::Store(k)
            }));
            return Ok(());
        }
        // Keep callbacks and operand evaluation outside the record lock.
        let n = self.types.size(ty);
        let desired = self.save_word()?;
        let object = self.save_word()?;
        let saved = if exchange { Some(self.slot(n)?) } else { None };
        self.emit(Atomic(A::Lock));
        if let Some(tmp) = saved {
            self.f
                .ops
                .extend([Addr(tmp), Local(object, K::UL), Copy(n), Pop]);
        }
        self.f.ops.extend([
            Local(object, K::UL),
            Local(desired, K::UL),
            Copy(n),
            Pop,
            Atomic(A::Unlock),
        ]);
        self.emit(saved.map_or(Local(desired, K::UL), Addr));
        Ok(())
    }
    fn atomic_compare(&mut self, ty: T) -> Result<()> {
        if !self.types.indirect(ty) {
            self.emit(Atomic(A::Compare(self.types.kind(ty))));
            return Ok(());
        }
        let n = self.types.size(ty);
        let desired = self.save_word()?;
        let expected = self.save_word()?;
        let object = self.save_word()?;
        let same = self.label();
        let end = self.label();
        self.f.ops.extend([
            Atomic(A::Lock),
            Local(object, K::UL),
            Local(expected, K::UL),
            Kst(n as i64),
            Memory(Bytes::Compare),
            Jz(same),
            Local(expected, K::UL),
            Local(object, K::UL),
            Copy(n),
            Pop,
            Kst(0),
            Jump(end),
            Label(same),
            Local(object, K::UL),
            Local(desired, K::UL),
            Copy(n),
            Pop,
            Kst(1),
            Label(end),
            Atomic(A::Unlock),
        ]);
        Ok(())
    }
    pub(super) fn atomic_modify(&mut self, e: Expr, op: B, rhs: T, post: bool) -> Result<Expr> {
        if !e.lvalue() || e.qualifiers.readonly() {
            return Err(self.err("expected modifiable atomic lvalue"));
        }
        let ty = self.types.unqualified(e.ty);
        let k = self.types.kind(ty);
        if matches!(op, B::Add | B::Sub)
            && integral(rhs)
            && underlying(ty) != BOOL
            && precision(ty).is_none()
            && (integral(ty) || matches!(self.types[ty], Type::Ptr(..)))
        {
            if let Some(elem) = self.types.element(ty) {
                if self.types.size(elem) == 0 {
                    return Err(self.err("pointer to incomplete type"));
                }
                self.byte_count(elem);
                self.emit(Bin(B::Mul, K::L));
            } else {
                self.convert(rhs, ty)?;
            }
            if op == B::Sub {
                self.f.ops.extend([Kst(-1), Bin(B::Mul, k)]);
            }
            self.emit(Atomic(A::FetchAdd(k, post)));
            return Ok(val(ty));
        }
        if complex(ty) || wide(ty) {
            let arg = self.save_word()?;
            let object = self.save_word()?;
            self.emit(Local(object, K::UL));
            self.atomic_load(ty)?;
            let expected = self.save_word()?;
            let retry = self.label();
            self.f.ops.extend([
                Label(retry),
                Local(object, K::UL),
                Local(expected, K::UL),
                Local(expected, K::UL),
            ]);
            let mark = self.f.ops.len();
            self.emit(Local(arg, K::UL));
            let calc = self.combine(ty, rhs, op, mark)?;
            self.convert(calc, ty)?;
            self.emit(Dup);
            let desired = self.save_word()?;
            self.atomic_compare(ty)?;
            self.f.ops.extend([
                Jz(retry),
                Local(if post { expected } else { desired }, K::UL),
            ]);
            return Ok(val(ty));
        }
        if self.types.record(ty) || ty == NULLPTR || self.types.record(rhs) || rhs == VOID {
            return Err(self.err("invalid atomic compound assignment"));
        }
        // Materialize both operands once. Only the pure computation of
        // the candidate is retried when compare-exchange reports a race.
        let arg = self.save_word()?;
        let object = self.save_word()?;
        let expected = self.slot(8)?;
        let retry = self.label();
        self.f.ops.extend([
            Addr(expected),
            Local(object, K::UL),
            Atomic(A::Load(k)),
            Store(k),
            Pop,
            Label(retry),
            Local(object, K::UL),
            Addr(expected),
            Local(expected, k),
        ]);
        let mark = self.f.ops.len();
        self.emit(Local(arg, K::UL));
        let calc = self.combine(ty, rhs, op, mark)?;
        self.convert(calc, ty)?;
        let result = if post {
            Local(expected, k)
        } else {
            self.emit(Dup);
            Local(self.save_word()?, K::UL)
        };
        self.f
            .ops
            .extend([Atomic(A::Compare(k)), Jz(retry), result]);
        Ok(val(ty))
    }
    pub(super) fn atomic_builtin(&mut self, op: &str) -> Result<Expr> {
        self.need("(")?;
        if matches!(op, "fence" | "signal_fence") {
            self.need(")")?;
            self.f.ops.extend([
                Atomic(if op == "fence" {
                    A::Fence
                } else {
                    A::CompilerFence
                }),
                Kst(0),
            ]);
            return Ok(val(VOID));
        }
        let ptr = self.expr(1)?;
        let p = self.load(ptr)?;
        let Type::Ptr(obj, qualifiers) = self.types[p] else {
            return Err(self.err("expected pointer to atomic object"));
        };
        let Type::Atomic(ty) = self.types[obj] else {
            return Err(self.err("expected pointer to atomic object"));
        };
        if op == "lock_free" {
            self.need(")")?;
            self.f
                .ops
                .extend([Pop, Kst(i64::from(!self.types.indirect(ty)))]);
            return Ok(val(BOOL));
        }
        if op == "load" {
            self.need(")")?;
            self.atomic_load(ty)?;
            return Ok(val(ty));
        }
        if qualifiers.readonly() {
            return Err(self.err("cannot modify const atomic object"));
        }
        self.need(",")?;
        if op == "compare" {
            let expr = self.expr(1)?;
            let expected = self.load(expr)?;
            if !matches!(self.types[expected],Type::Ptr(x,q) if !q.readonly() && self.types.compatible(x,ty))
            {
                return Err(self.err("incompatible expected pointer for atomic comparison"));
            }
            self.need(",")?;
        }
        let e = self.expr(1)?;
        let rhs = self.load(e)?;
        self.need(")")?;
        if matches!(op, "compare" | "store" | "exchange") {
            let rhs = self.assignment_source(e, rhs, ty);
            self.convert(rhs, ty)?;
            if op == "compare" {
                self.atomic_compare(ty)?;
                return Ok(val(BOOL));
            }
            self.atomic_write(ty, op == "exchange")?;
            return Ok(val(if op == "store" { VOID } else { ty }));
        }
        let bin = match op {
            "add" => B::Add,
            "sub" => B::Sub,
            "or" => B::Or,
            "xor" => B::Xor,
            "and" => B::And,
            _ => return Err(self.err("unknown atomic operation")),
        };
        if !(integral(ty)
            || matches!(self.types[ty], Type::Ptr(..)) && matches!(bin, B::Add | B::Sub))
        {
            return Err(self.err("atomic fetch requires integer or pointer"));
        }
        self.atomic_modify(place(obj), bin, rhs, true)
    }
}
