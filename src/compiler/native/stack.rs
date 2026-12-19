//! Shared lowering for register machines with 16-byte evaluation slots.
//! Cache the top values within each basic block. Flush in source order
//! at control-flow boundaries, calls and stack adjustments.
use super::super::ir::Op;
use super::*;
impl Function {
    // A complete byte primitive whose operands are the incoming arguments.
    // Each backend can consume the registers before building a frame.
    pub(super) fn byte_primitive(&self) -> Option<Bytes> {
        let [args @ .., Memory(kind), Ret] = self.ops.as_slice() else {
            return None;
        };
        let arity = if *kind == Bytes::Length { 1 } else { 3 };
        if args.len() != arity || self.params.len() != arity {
            return None;
        }
        args.iter()
            .enumerate()
            .all(|(i, &op)| op == Local((i + 1) * 8, self.params[i]))
            .then_some(*kind)
    }
}
impl Encoder {
    // A fixed-argument callee can consume the expression registers already
    // populated by its caller. Entry points, structure returns
    // and symbols visible to another translation unit keep the stack ABI.
    pub(super) fn select_calls(
        &mut self,
        m: &Module,
        live: &[bool],
        public: Option<&alloc::collections::BTreeSet<usize>>,
    ) {
        self.calls = m
            .funcs
            .iter()
            .enumerate()
            .map(|(id, f)| {
                if f.ops.is_empty() || f.variadic || f.ops.contains(&Va) {
                    CallKind::Variadic
                } else if live[id]
                    && id != 0
                    && id != m.main
                    && Some(id) != m.finish
                    && f.params.len() <= 6
                    && (self.target.arch != Architecture::X86_64
                        || (!self.cooperative && f.params.len() <= super::expression::REGS.len()))
                    && !f.returns_record
                    && !public.is_some_and(|p| p.contains(&id))
                {
                    CallKind::Registers
                } else {
                    CallKind::Stack
                }
            })
            .collect();
        // A whole image can also agree on register passing for calls
        // through compatible fixed prototypes. Keep an arity on the
        // stack if a possible target needs the startup or worker ABI.
        // Separate units share no such closed set of targets.
        let mut addressed = Vec::new();
        self.indirect = if public.is_some() || self.cooperative {
            0
        } else if self.target.arch == Architecture::X86_64 {
            0b111110
        } else {
            0b1111110
        };
        for (f, &reachable) in m.funcs.iter().zip(live) {
            if !reachable {
                continue;
            }
            for &op in &f.ops {
                match op {
                    Func(id) => addressed.push(id),
                    Direct(id, n, _)
                        if n as usize != m.funcs[id].params.len() && self.uses_registers(id) =>
                    {
                        self.calls[id] = CallKind::Stack;
                    }
                    Trap(Sys::Spawn | Sys::Context) => self.indirect &= !(1 << 1),
                    _ => {}
                }
            }
        }
        for &id in &addressed {
            let f = &m.funcs[id];
            let n = f.params.len();
            if !f.variadic && !f.returns_record && n <= 6 && !self.uses_registers(id) {
                self.indirect &= !(1 << n);
            }
        }
        for id in addressed {
            if self.uses_registers(id) && !self.indirect_registers(m.funcs[id].params.len() as u32)
            {
                self.calls[id] = CallKind::Stack;
            }
        }
        // For x86, keep the hardware return predictor for terminal
        // calls. Forward the return address along chains of tail calls,
        // including all edges of mutually recursive register callees.
        if self.target.arch == Architecture::X86_64 {
            for (i, f) in m.funcs.iter().enumerate() {
                if self.uses_registers(i)
                    && f.ops
                        .windows(2)
                        .any(|p| matches!(*p, [Direct(id, ..), Ret] if self.uses_registers(id)))
                    && f.reusable_frame()
                {
                    self.calls[i] = CallKind::Chain;
                }
            }
        }
    }
    pub(super) fn indirect_registers(&self, n: u32) -> bool {
        n <= 6 && self.indirect & (1 << n) != 0
    }
    pub(super) fn uses_registers(&self, id: usize) -> bool {
        matches!(
            self.calls.get(id),
            Some(CallKind::Registers | CallKind::Chain)
        )
    }
    // Fixed parameters live in the caller-provided slots until return.
    // Variadic callees compact the unnamed tail and retain a local copy
    // of the named parameters, whose original offsets depend on argc.
    pub(super) fn stack_frame(&mut self, f: &Function) -> (usize, bool) {
        let va = f.variadic || f.ops.iter().any(|op| matches!(op, Va));
        self.incoming = if va || self.register_params {
            0
        } else {
            f.params.len() * 8
        };
        self.result_slot = 16 * usize::from(f.returns_record);
        (
            (f.frame - self.incoming + 8 * usize::from(va)).next_multiple_of(16),
            va,
        )
    }
    pub(super) fn stack_offset(&self, slot: usize) -> i64 {
        if slot <= self.incoming {
            (16 + self.result_slot + (self.incoming - slot) * 2) as i64
        } else {
            self.incoming as i64 - slot as i64
        }
    }
}
pub(super) trait Machine {
    const FP: u32;
    const SP: u32;
    const DISCARD: u32;
    /// First of three consecutive scratch registers for arguments and results.
    const ARG: u32;
    const FIRST: u32;
    const COUNT: u32;
    const MASK_BRANCH: bool = false;
    fn masked_branch(&mut self, _x: u32, _bits: u64, _zero: bool, _range: Reach) -> usize {
        unreachable!()
    }
    const POST_INDEXED: bool = false;
    fn post_load(&mut self, _d: u32, _base: u32, _k: K, _delta: i32) {
        unreachable!()
    }
    fn extract(&mut self, d: u32, x: u32, shift: u32, width: u32);
    fn evaluation_base(&self) -> u32 {
        Self::FIRST
    }
    fn capacity(&self) -> u32 {
        Self::COUNT
    }
    fn pos(&self) -> usize;
    fn encoder(&mut self) -> &mut Encoder;
    fn dispatch(&mut self, x: u32, t: &JumpTable, near: bool) -> Option<usize>;
    fn mov(&mut self, to: u32, from: u32);
    fn imm(&mut self, r: u32, val: i64);
    fn add(&mut self, to: u32, from: u32, n: i64);
    fn frame_address(&mut self, to: u32, slot: usize) {
        let off = self.encoder().stack_offset(slot);
        self.add(to, Self::FP, off);
    }
    fn source_reg(&self, _slot: usize, _k: K) -> Option<u32> {
        None
    }
    fn read_reg(&self, slot: usize, k: K, _tail: &[Op]) -> Option<u32> {
        self.source_reg(slot, k)
    }
    fn global_reg(&self, _off: usize) -> Option<u32> {
        None
    }
    fn constant_reg(&self, _v: i64) -> Option<u32> {
        None
    }
    fn local_reg(&self, _slot: usize) -> Option<u32> {
        None
    }
    fn push(&mut self, r: u32);
    fn pop(&mut self, r: u32);
    fn address(&mut self, reg: u32, index: usize, func: bool);
    fn protect_call(&mut self, _pc: usize, _restore: bool) {}
    fn call(&mut self, target: Option<usize>, n: usize);
    fn invoke(&mut self);
    fn normalize(&mut self, k: K, r: u32);
    fn extend_to(&mut self, k: K, d: u32, x: u32) {
        self.mov(d, x);
        self.normalize(k, d);
    }
    fn cast(&mut self, a: K, b: K);
    fn fused_operand(&self, _op: Op, _tail: &[Op]) -> Option<(B, Option<u32>)> {
        None
    }
    fn fused(&mut self, _op: Op, _user: B, _d: u32, _x: u32, _y: u32, _factor: Option<u32>) {
        unreachable!()
    }
    fn result_kind(&self, _b: B, k: K, _tail: &[Op]) -> K {
        k
    }
    fn immediate(&mut self, op: B, k: K, n: i32, d: u32, x: u32);
    fn reciprocal(&mut self, op: B, d: u32, x: u32, p: division::Reciprocal);
    fn div_shift(&mut self, b: B, k: K, d: u32, x: u32, s: u32) {
        if k.unsigned() && b == B::Div {
            self.immediate(B::Shr, k, s as i32, d, x);
        } else {
            self.imm(Self::ARG + 1, 1i64 << s);
            self.bin(b, k, d, x, Self::ARG + 1);
        }
    }
    fn indexed(&mut self, d: u32, base: u32, index: u32, stride: i32, load: Option<Op>) {
        let offset = if stride == 1 {
            index
        } else {
            let tmp = Self::ARG + 2;
            self.immediate(B::Mul, K::UL, stride, tmp, index);
            tmp
        };
        self.bin(B::Add, K::UL, d, base, offset);
        match load {
            Some(Load(k)) => self.mem(true, k, d, d, 0),
            Some(ReadBytes(k, big)) => self.read_bytes(k, big, d, d),
            _ => {}
        }
    }
    fn prologue(&mut self, f: &Function) -> usize;
    fn restore_frame(&mut self);
    fn ret(&mut self);
    fn mem(&mut self, load: bool, k: K, r: u32, base: u32, off: i64);
    fn write_bytes(&mut self, k: K, big: bool, x: u32, p: u32);
    fn read_bytes(&mut self, k: K, big: bool, d: u32, p: u32);
    fn lane_prefix(&mut self, _f: &Function, _pc: usize) {}
    fn counted(&mut self, _ops: &[Op]) -> Option<usize> {
        None
    }
    fn fixed_bytes(&mut self, _size: usize, _dst: u32, _src: Option<u32>) -> bool {
        false
    }
    fn move_bytes(&mut self, fill: bool);
    fn bytes(&mut self, b: Bytes);
    fn vla(&mut self, op: Op, slot: usize);
    fn tls(&mut self);
    fn atomic(&mut self, a: A);
    fn trap(&mut self, s: Sys);
    fn patch(&mut self, at: usize, dest: usize) -> Result<()>;
    fn label(&mut self) {}
    fn jump(&mut self) -> usize;
    fn jump_zero(&mut self, x: u32, near: bool) -> usize;
    fn compare(&mut self, b: B, k: K, x: u32, y: u32, near: bool) -> usize;
    fn compare_imm(&mut self, b: B, k: K, x: u32, v: i64, near: bool) -> usize {
        self.imm(Self::ARG + 1, v);
        self.compare(b, k, x, Self::ARG + 1, near)
    }
    fn bin(&mut self, b: B, k: K, d: u32, x: u32, y: u32);
    fn select(&mut self, b: B, k: K, d: u32, x: u32, y: u32) -> Result<()> {
        let otherwise = self.compare(b, k, x, y, true);
        self.mov(d, x);
        let done = self.jump();
        self.patch(otherwise, self.pos())?;
        self.mov(d, y);
        self.patch(done, self.pos())
    }
    fn clz(&mut self, d: u32, x: u32);
    fn sqrt(&mut self, d: u32, x: u32);
}

// Source registers borrowed from promoted locals never overlap evaluation
// slots. Defer their copies until an operation would overwrite a source.
#[derive(Default)]
struct Values {
    len: u32,
    registers: [u32; 16],
}
impl Values {
    fn read(&self, i: u32) -> u32 {
        self.registers[i as usize]
    }
    fn borrow<M: Machine>(&mut self, a: &mut M, r: u32) {
        self.next(a);
        self.registers[(self.len - 1) as usize] = r;
    }
    fn preserve<M: Machine>(&mut self, a: &mut M, r: u32) {
        for i in 0..self.len {
            if self.read(i) == r {
                let d = a.evaluation_base() + i;
                a.mov(d, r);
                self.registers[i as usize] = d;
            }
        }
    }
    fn flush<M: Machine>(&mut self, a: &mut M) {
        for i in 0..self.len {
            a.push(self.read(i));
        }
        self.len = 0;
    }
    // A nested call can leave the first arguments on the stack. Move
    // registers backwards only in that case, preserving the unread prefix.
    fn prepare_call<M: Machine>(&mut self, a: &mut M, n: u32, indirect: bool) {
        let base = M::FIRST;
        if self.len >= n {
            let prefix = self.len - n;
            for i in 0..prefix.saturating_sub(u32::from(indirect)) {
                a.push(self.read(i));
            }
            if indirect {
                if prefix == 0 {
                    a.pop(M::ARG);
                } else {
                    a.mov(M::ARG, self.read(prefix - 1));
                }
            }
            for i in 0..n {
                a.mov(base + i, self.read(prefix + i));
            }
        } else {
            let spilled = n - self.len;
            for i in (0..self.len).rev() {
                a.mov(base + spilled + i, self.read(i));
            }
            for i in (0..spilled).rev() {
                a.pop(base + i);
            }
            if indirect {
                a.pop(M::ARG);
            }
        }
        self.len = 0;
    }
    fn next<M: Machine>(&mut self, a: &mut M) -> u32 {
        if self.len == a.capacity() {
            self.flush(a);
        }
        let r = a.evaluation_base() + self.len;
        self.registers[self.len as usize] = r;
        self.len += 1;
        r
    }
    fn take<M: Machine>(&mut self, a: &mut M, fallback: u32) -> u32 {
        if self.len == 0 {
            a.pop(fallback);
            fallback
        } else {
            self.len -= 1;
            self.read(self.len)
        }
    }
    // A returned scalar has exactly one consumer. Produce it in the ABI
    // result register and let Ret perform the normal epilogue.
    fn result<M: Machine>(&mut self, a: &mut M, next: Option<&Op>) -> u32 {
        if self.len == 0 && next == Some(&Ret) {
            self.borrow(a, M::ARG);
            M::ARG
        } else {
            self.next(a)
        }
    }

    // A promoted local can be the destination of the instruction
    // producing its value. Preserve any earlier use still on the stack.
    fn destination<M: Machine>(&mut self, a: &mut M, code: &[Op], pc: &mut usize, k: K) -> u32 {
        if let Some(&Save(slot, t)) = code.get(*pc)
            && (k == t || Encoder::trivial_cast(k, t))
            && let Some(r) = a.source_reg(slot, t)
        {
            self.preserve(a, r);
            *pc += 1;
            return r;
        }
        self.result(a, code.get(*pc))
    }
    // Argument registers never alias the evaluation cache. Consume operands
    // before flushing live values so intrinsics avoid a stack round trip.
    fn argument<M: Machine>(&mut self, a: &mut M, reg: u32) {
        let x = self.take(a, reg);
        a.mov(reg, x);
    }
    fn save<M: Machine>(&mut self, a: &mut M, reg: u32) {
        let d = self.next(a);
        a.mov(d, reg);
    }
}

// A value-producing store has the type of its destination. Only an
// immediately preceding producer can establish that its high bits already
// have that representation. A label, call or stack permutation breaks it.
pub(super) fn canonical(producer: Op, k: K) -> bool {
    if k.size() == 8 {
        return true;
    }
    let from = match producer {
        Kst(v) => return k.normalize(v) == v,
        Bin(b, _) if b.comparison() => return true,
        Load(t)
        | Local(_, t)
        | Store(t)
        | ReadBytes(t, _)
        | Cast(_, t)
        | Bin(_, t)
        | Immediate(_, t, _)
        | Select(_, t) => t,
        _ => return false,
    };
    from == k || Encoder::trivial_cast(from, k)
}

fn field(ops: &[Op]) -> Option<(usize, i64, K)> {
    match *ops {
        [Load(k), ..] => Some((1, 0, k)),
        [Offset(n), Load(k), ..] => Some((2, n, k)),
        [Immediate(B::Add, K::L | K::UL, n), Load(k), ..] => Some((2, i64::from(n), k)),
        [Immediate(B::Sub, K::L | K::UL, n), Load(k), ..] => Some((2, -i64::from(n), k)),
        _ => None,
    }
}

// Try the shortest branch form first. When a target cannot be reached,
// repeat the function with a wider displacement, never truncate a label.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Reach {
    Bit,
    Conditional,
    Long,
}

// Consume only an integer test. In particular a wider mask truncated by
// a cast before the comparison is not a test of the original bits.
fn masked_test(ops: &[Op]) -> Option<(u64, bool, usize, usize)> {
    let (bits, n) = match *ops {
        [Immediate(B::And, K::U | K::I, m), ..] => (m as u32 as u64, 1),
        [Immediate(B::And, K::UL | K::L, m), ..] => (m as u64, 1),
        [
            Immediate(B::Shr, k @ (K::I | K::U | K::L | K::UL), s),
            Immediate(B::And, K::I | K::U | K::L | K::UL, 1),
            ..,
        ] if (0..(8 * k.size()) as i32).contains(&s) => (1u64 << s, 2),
        [Immediate(B::Shr, k @ (K::I | K::U | K::L | K::UL), s), ..]
            if s == (8 * k.size()) as i32 - 1 =>
        {
            (1u64 << s, 1)
        }
        _ => return None,
    };
    match ops[n..] {
        [Jz(l), ..] => Some((bits, true, l, n + 1)),
        [Kst(0), Bin(b @ (B::Eq | B::Ne), k), Jz(l), ..]
            if !k.real()
                && (n == 2 || k.size() == 8 || bits <= u32::MAX as u64 && k.size() == 4) =>
        {
            Some((bits, b == B::Ne, l, n + 3))
        }
        _ => None,
    }
}

pub(super) fn function<M: Machine>(mut a: M, f: &Function, range: Reach) -> Result<()> {
    let near = range != Reach::Long;
    let (r0, r1, r2) = (M::ARG, M::ARG + 1, M::ARG + 2);
    let tail_calls = f.reusable_frame();
    let size = a.prologue(f);
    let mut labels = vec![0; f.labels];
    let mut branches = Vec::new();
    let mut tables = Vec::new();
    let mut values = Values::default();
    let mut pc = 0;
    let mut destination = None;
    while pc < f.ops.len() {
        let op = f.ops[pc];
        if let Some((end, slot, k)) = destination
            && end == pc
        {
            let x = values.take(&mut a, r0);
            if let Some(r) = a.local_reg(slot) {
                values.preserve(&mut a, r);
            }
            a.mem(false, k, x, M::FP, -(slot as i64));
            destination = None;
            pc += 2;
            continue;
        }
        // A nonescaping pointer updated immediately before dereferencing
        // its old value can use a load with writeback. Preserve any other
        // live copy and keep the load destination distinct from the base.
        if M::POST_INDEXED
            && let Local(s, t @ (K::L | K::UL)) = op
            && let [Update(s2, t2, n), Load(k), ..] = f.ops[pc + 1..]
            && s2 == s
            && t == t2
            && (-256..256).contains(&n)
            && let Some(base) = a.local_reg(s)
        {
            pc += 3;
            values.preserve(&mut a, base);
            let d = if matches!(f.ops.get(pc),Some(Save(slot,_)) if *slot==s) {
                values.next(&mut a)
            } else {
                values.destination(&mut a, &f.ops, &mut pc, k)
            };
            a.post_load(d, base, k, n);
            continue;
        }
        if matches!(op, Dup | Offset(_) | Immediate(B::Add, ..))
            && let Some(m) = patterns::Modify::parse(&f.ops[pc..])
        {
            let p = values.take(&mut a, r0);
            let offset = i64::from(m.disp);
            let width = if m.kind.size() <= 4 { K::U } else { K::UL };
            a.mem(true, m.kind, r2, p, offset);
            match m.rhs {
                Kst(n) => a.immediate(m.op, width, n as i32, r2, r2),
                Local(s, k) => {
                    let r = if let Some(x) = a.source_reg(s, k) {
                        x
                    } else {
                        a.mem(true, k, r1, M::FP, -(s as i64));
                        r1
                    };
                    a.bin(m.op, width, r2, r2, r);
                }
                _ => unreachable!(),
            }
            a.mem(false, m.kind, r2, p, offset);
            pc += m.len;
            continue;
        }
        // Use a promoted pointer directly as the load base, including a
        // field displacement when the target instruction can encode one.
        if let Local(slot, K::L | K::UL) = op
            && let Some(base) = a.local_reg(slot)
            && let Some((n, offset, k)) = field(&f.ops[pc + 1..])
        {
            pc += n + 1;
            let d = values.destination(&mut a, &f.ops, &mut pc, k);
            a.mem(true, k, d, base, offset);
            continue;
        }
        if M::MASK_BRANCH
            && matches!(op, Immediate(B::And | B::Shr, ..))
            && let Some((bits, zero, l, n)) = masked_test(&f.ops[pc..])
        {
            let x = values.take(&mut a, r0);
            values.flush(&mut a);
            branches.push((a.masked_branch(x, bits, zero, range), l));
            pc += n;
            continue;
        }
        if matches!(op, Offset(_) | Immediate(..))
            && let Some((n, offset, k)) = field(&f.ops[pc..])
        {
            let p = values.take(&mut a, r0);
            pc += n;
            let d = values.destination(&mut a, &f.ops, &mut pc, k);
            a.mem(true, k, d, p, offset);
            continue;
        }
        if matches!(op, Label(_)) {
            values.flush(&mut a);
            a.label();
            if !f.volatile
                && let Some(n) = a.counted(&f.ops[pc..])
            {
                pc += n;
                continue;
            }
        }
        pc += 1;
        match op {
            Volatile => {}
            Kst(0) if let Some(&StoreAt(k, disp)) = f.ops.get(pc) => {
                let p = values.take(&mut a, r0);
                a.mem(false, k, M::DISCARD, p, i64::from(disp));
                pc += 1;
            }
            Kst(0)
                if let [Store(k), Pop, ..] = f.ops[pc..]
                    && destination.is_none_or(|(end, _, _)| end != pc) =>
            {
                let p = values.take(&mut a, r0);
                a.mem(false, k, M::DISCARD, p, 0);
                pc += 2;
            }
            Kst(n)
                if let [Bin(b @ (B::Div | B::Rem), k), ..] = f.ops[pc..]
                    && !k.real()
                    && k.size() >= 4
                    && (k.unsigned() || n > 0)
                    && (n as u64).is_power_of_two()
                    && n.trailing_zeros() < (k.size() as u32) * 8 =>
            {
                let x = values.take(&mut a, r0);
                pc += 1;
                let d = values.destination(&mut a, &f.ops, &mut pc, k);
                a.div_shift(b, k, d, x, n.trailing_zeros());
            }
            Kst(n)
                if let [Bin(b @ (B::Div | B::Rem), k), ..] = f.ops[pc..]
                    && let Some(plan) = division::Reciprocal::new(k, n) =>
            {
                let x = values.take(&mut a, r0);
                pc += 1;
                let d = values.destination(&mut a, &f.ops, &mut pc, k);
                a.reciprocal(b, d, x, plan);
            }
            Kst(v)
                if let [Bin(b, k), Jz(label), ..] = f.ops[pc..]
                    && b.comparison()
                    && !k.real() =>
            {
                let x = values.take(&mut a, r0);
                values.flush(&mut a);
                branches.push((a.compare_imm(b, k, x, v, near), label));
                pc += 2;
            }
            Kst(v)
                if let Some(&Bin(b, k)) = f.ops.get(pc)
                    && b.comparison()
                    && !k.real()
                    && let Ok(n) = i32::try_from(v)
                    && k.normalize(v) == v =>
            {
                let x = values.take(&mut a, r0);
                pc += 1;
                let d = values.destination(&mut a, &f.ops, &mut pc, K::I);
                a.immediate(b, k, n, d, x);
            }
            Kst(v)
                if let Some(&Save(slot, k)) = f.ops.get(pc)
                    && let Some(r) = a.local_reg(slot) =>
            {
                values.preserve(&mut a, r);
                a.imm(r, k.normalize(v));
                pc += 1;
            }
            Kst(v) if let Some(r) = a.constant_reg(v) => values.borrow(&mut a, r),
            Kst(v) => {
                let d = values.result(&mut a, f.ops.get(pc));
                a.imm(d, v);
            }
            Addr(n) => {
                if destination.is_none()
                    && let Some((off, k)) = Encoder::local_destination(&f.ops[pc..])
                {
                    destination = Some((pc + off, n, k));
                } else {
                    let d = values.next(&mut a);
                    a.frame_address(d, n);
                }
            }
            Global(off) if let Some(base) = a.global_reg(off) => values.borrow(&mut a, base),
            Global(off) | Func(off) => {
                let d = values.destination(&mut a, &f.ops, &mut pc, K::UL);
                a.address(d, off, matches!(op, Func(_)));
            }
            Local(slot, k) if let Some(r) = a.read_reg(slot, k, &f.ops[pc..]) => {
                values.borrow(&mut a, r)
            }
            Local(slot, k) => {
                let d = values.destination(&mut a, &f.ops, &mut pc, k);
                a.mem(true, k, d, M::FP, -(slot as i64));
            }
            StoreAt(k, disp) => {
                let x = values.take(&mut a, r0);
                let p = values.take(&mut a, r1);
                a.mem(false, k, x, p, i64::from(disp));
            }
            WriteBytes(k, big) => {
                let x = values.take(&mut a, r0);
                let p = values.take(&mut a, r1);
                a.write_bytes(k, big, x, p);
            }
            ReadBytes(k, big) => {
                let p = values.take(&mut a, r0);
                let d = values.destination(&mut a, &f.ops, &mut pc, k);
                a.read_bytes(k, big, d, p);
            }
            Load(k) => {
                let p = values.take(&mut a, r0);
                let d = values.destination(&mut a, &f.ops, &mut pc, k);
                a.mem(true, k, d, p, 0);
            }
            Save(slot, k) => {
                let x = values.take(&mut a, r0);
                if let Some(r) = a.local_reg(slot) {
                    values.preserve(&mut a, r);
                }
                a.mem(false, k, x, M::FP, -(slot as i64));
                if a.local_reg(slot).is_none() && f.ops.get(pc) == Some(&Local(slot, k)) {
                    let d = values.next(&mut a);
                    if pc > 1 && canonical(f.ops[pc - 2], k) {
                        a.mov(d, x);
                    } else {
                        a.extend_to(k, d, x);
                    }
                    pc += 1;
                }
            }
            Store(k) if f.ops.get(pc) == Some(&Pop) => {
                let x = values.take(&mut a, r0);
                let p = values.take(&mut a, r1);
                a.mem(false, k, x, p, 0);
                pc += 1;
            }
            Store(k) => {
                let x = values.take(&mut a, r0);
                let p = values.take(&mut a, r1);
                a.mem(false, k, x, p, 0);
                let ready = pc > 1 && canonical(f.ops[pc - 2], k);
                let d = values.destination(&mut a, &f.ops, &mut pc, k);
                if ready {
                    a.mov(d, x);
                } else {
                    a.extend_to(k, d, x);
                }
            }
            Pair(k, slot) => {
                let y = values.take(&mut a, r2);
                let x = values.take(&mut a, r1);
                a.frame_address(r0, slot);
                a.mem(false, k, x, r0, 0);
                a.mem(false, k, y, r0, k.size() as i64);
                values.save(&mut a, r0);
            }
            Offset(n) => {
                let x = values.take(&mut a, r0);
                let d = values.destination(&mut a, &f.ops, &mut pc, K::UL);
                a.add(d, x, n);
            }
            // Keep the original address alive and load through it directly.
            Dup if values.len != 0
                && let Some(&Load(k)) = f.ops.get(pc) =>
            {
                let base = values.read(values.len - 1);
                pc += 1;
                let d = values.destination(&mut a, &f.ops, &mut pc, k);
                a.mem(true, k, d, base, 0);
            }
            Dup => {
                let d = values.next(&mut a);
                if d == a.evaluation_base() {
                    a.mem(true, K::UL, d, M::SP, 0)
                } else {
                    a.mov(d, values.read(values.len - 2))
                }
            }
            Pop => {
                values.take(&mut a, M::DISCARD);
            }
            Swap => {
                values.argument(&mut a, r0);
                values.argument(&mut a, r1);
                values.save(&mut a, r0);
                values.save(&mut a, r1);
            }
            Rot => {
                values.argument(&mut a, r2);
                values.argument(&mut a, r1);
                values.argument(&mut a, r0);
                values.save(&mut a, r1);
                values.save(&mut a, r2);
                values.save(&mut a, r0);
            }
            Cast(from, to) => {
                if !Encoder::trivial_cast(from, to) {
                    let x = values.take(&mut a, r0);
                    if !from.real() && !to.real() {
                        let d = values.destination(&mut a, &f.ops, &mut pc, to);
                        a.extend_to(to, d, x);
                    } else {
                        a.mov(r0, x);
                        a.cast(from, to);
                        values.save(&mut a, r0);
                    }
                }
            }
            LeadingZeros => {
                let x = values.take(&mut a, r0);
                let d = values.next(&mut a);
                a.clz(d, x);
            }
            SquareRoot => {
                let x = values.take(&mut a, r0);
                let d = values.result(&mut a, f.ops.get(pc));
                a.sqrt(d, x);
            }
            // A pointer-width multiply and add can share one address
            // calculation. Multiplication in a narrower type must wrap
            // or sign-extend before participating in pointer arithmetic.
            Immediate(B::Mul, K::UL | K::L, _) | Bin(B::Add, K::UL | K::L)
                if (matches!(op, Bin(..))
                    && matches!(f.ops.get(pc), Some(Load(_) | ReadBytes(..))))
                    || matches!(op, Immediate(..))
                        && matches!(f.ops.get(pc), Some(Bin(B::Add, K::UL | K::L))) =>
            {
                let stride = if let Immediate(_, _, s) = op {
                    pc += 1;
                    s
                } else {
                    1
                };
                let (load, k) = match f.ops.get(pc).copied() {
                    Some(op @ (Load(k) | ReadBytes(k, _))) => {
                        pc += 1;
                        (Some(op), k)
                    }
                    _ => (None, K::UL),
                };
                let index = values.take(&mut a, r1);
                let base = values.take(&mut a, r0);
                let d = values.destination(&mut a, &f.ops, &mut pc, k);
                a.indexed(d, base, index, stride, load);
            }
            Select(b, k) => {
                let y = values.take(&mut a, r1);
                let x = values.take(&mut a, r0);
                let d = values.destination(&mut a, &f.ops, &mut pc, k);
                a.select(b, k, d, x, y)?;
            }
            // The mask must not include any bits filled by an
            // arithmetic shift. The extracted value is nonnegative.
            Immediate(B::Shr, k @ (K::I | K::U | K::L | K::UL), n)
                if n >= 0
                    && let [Immediate(B::And, t @ (K::I | K::U | K::L | K::UL), m), ..] =
                        f.ops[pc..]
                    && m > 0
                    && (m as u32 + 1).is_power_of_two()
                    && (n as u32) + m.count_ones() <= (k.size() * 8) as u32 =>
            {
                let x = values.take(&mut a, r0);
                pc += 1;
                let d = values.destination(&mut a, &f.ops, &mut pc, t);
                a.extract(d, x, n as u32, m.count_ones());
            }
            Immediate(_, k, _) | Bin(B::Mul, k)
                if let Some((user, local)) = a.fused_operand(op, &f.ops[pc..]) =>
            {
                let factor = matches!(op, Bin(..)).then(|| values.take(&mut a, r2));
                let x = values.take(&mut a, r0);
                let y = local.unwrap_or_else(|| values.take(&mut a, r1));
                pc += 1 + usize::from(local.is_some());
                let d = values.destination(&mut a, &f.ops, &mut pc, k);
                a.fused(op, user, d, x, y, factor);
            }
            Bin(b, k) => {
                let y = values.take(&mut a, r1);
                let x = values.take(&mut a, r0);
                if b.comparison()
                    && let Some(&Jz(l)) = f.ops.get(pc)
                {
                    values.flush(&mut a);
                    branches.push((a.compare(b, k, x, y, near), l));
                    pc += 1;
                } else {
                    let ty = if b.comparison() { K::I } else { k };
                    let emit = a.result_kind(b, k, &f.ops[pc..]);
                    let d = values.destination(&mut a, &f.ops, &mut pc, ty);
                    a.bin(b, emit, d, x, y);
                }
            }
            Immediate(b, k, n) => {
                let x = values.take(&mut a, r0);
                let emit = a.result_kind(b, k, &f.ops[pc..]);
                let d = values.destination(&mut a, &f.ops, &mut pc, k);
                a.immediate(b, emit, n, d, x);
            }
            Update(slot, k, n) if let Some(r) = a.local_reg(slot) => {
                values.preserve(&mut a, r);
                if a.source_reg(slot, k).is_some() {
                    a.immediate(B::Add, k, n, r, r);
                } else {
                    a.add(r, r, n as i64);
                }
            }
            Update(slot, k, n) => {
                a.mem(true, k, r0, M::FP, -(slot as i64));
                a.add(r0, r0, n as i64);
                a.mem(false, k, r0, M::FP, -(slot as i64));
            }
            Label(l) => labels[l] = a.pos(),
            Dispatch(id) => {
                let x = values.take(&mut a, r0);
                values.flush(&mut a);
                let t = &f.tables[id];
                if let Some(at) = a.dispatch(x, t, near) {
                    branches.push((at, t.fallback));
                }
                tables.push((a.encoder().reserve_table(t), id));
            }
            Jump(l) | Jz(l) => {
                if matches!(op, Jz(_)) {
                    let x = values.take(&mut a, r0);
                    values.flush(&mut a);
                    branches.push((a.jump_zero(x, near), l));
                } else {
                    values.flush(&mut a);
                    a.lane_prefix(f, pc - 1);
                    branches.push((a.jump(), l));
                }
            }
            Direct(_, n, _) | Call(n, ..) => {
                let indirect = matches!(op, Call(_, _, true)) && a.encoder().indirect_registers(n);
                let id = if let Direct(id, _, _) = op {
                    Some(id)
                } else {
                    None
                };
                if let Some(id) = id
                    && a.encoder().uses_registers(id)
                {
                    values.prepare_call(&mut a, n, false);
                    if tail_calls && f.ops.get(pc) == Some(&Ret) {
                        a.restore_frame();
                        let at = a.jump();
                        a.encoder().functions.push((at, id));
                        pc += 1;
                        continue;
                    }
                } else if indirect {
                    values.prepare_call(&mut a, n, true);
                } else {
                    values.flush(&mut a);
                }
                a.protect_call(pc - 1, false);
                if indirect {
                    a.invoke();
                } else {
                    a.call(id, n as usize);
                }
                a.protect_call(pc - 1, true);
                if matches!(f.ops.get(pc), Some(Pop)) {
                    pc += 1;
                } else if let Some(&Save(slot, k)) = f.ops.get(pc) {
                    a.mem(false, k, r0, M::FP, -(slot as i64));
                    pc += 1;
                } else if matches!(f.ops.get(pc), Some(Ret)) {
                    a.ret();
                    pc += 1;
                } else if field(&f.ops[pc..]).is_some()
                    || matches!(
                        f.ops[pc..],
                        [Jz(_) | Dispatch(_) | Store(_) | StoreAt(..) | Offset(_), ..]
                    )
                    || matches!(f.ops[pc..], [Kst(_), Bin(b,k), Jz(_), ..] if b.comparison() && !k.real())
                {
                    // Only a consumer that cannot overwrite the result
                    // register before reading it can borrow that register.
                    values.borrow(&mut a, r0);
                } else {
                    values.save(&mut a, r0);
                }
            }
            Va => {
                let d = values.next(&mut a);
                a.mem(true, K::UL, d, M::FP, -(size as i64));
            }
            Ret => {
                let x = values.take(&mut a, r0);
                a.mov(r0, x);
                a.ret();
                values.len = 0;
            }
            RetCopy(n) | Copy(n) => {
                let src = values.take(&mut a, r1);
                let ret = matches!(op, RetCopy(_));
                let mut dst = if ret {
                    a.mem(true, K::UL, r0, M::FP, 16);
                    r0
                } else {
                    values.take(&mut a, r0)
                };
                if !a.fixed_bytes(n, dst, Some(src)) {
                    a.mov(r1, src);
                    a.mov(r0, dst);
                    values.flush(&mut a);
                    a.imm(r2, n as i64);
                    a.move_bytes(false);
                    dst = r0;
                }
                if ret {
                    a.ret();
                } else if f.ops.get(pc) == Some(&Pop) {
                    pc += 1;
                } else {
                    values.save(&mut a, dst);
                }
            }
            Clear(n) => {
                let dst = values.take(&mut a, r0);
                if !a.fixed_bytes(n, dst, None) {
                    a.mov(r0, dst);
                    values.flush(&mut a);
                    a.imm(r1, 0);
                    a.imm(r2, n as i64);
                    a.move_bytes(true);
                }
            }
            StackAlloc(slot) | StackFree(slot) | ZeroVla(slot) => {
                values.flush(&mut a);
                a.vla(op, slot)
            }
            Memory(b) => {
                if b != Bytes::Length {
                    values.argument(&mut a, r2);
                    values.argument(&mut a, r1);
                }
                values.argument(&mut a, r0);
                values.flush(&mut a);
                a.bytes(b);
                if matches!(f.ops.get(pc), Some(Pop)) {
                    pc += 1;
                } else {
                    values.save(&mut a, r0);
                }
            }
            ThreadLocal => {
                values.flush(&mut a);
                a.tls()
            }
            Atomic(action) => {
                values.flush(&mut a);
                a.atomic(action)
            }
            Trap(s) => {
                values.flush(&mut a);
                a.trap(s);
                values.save(&mut a, r0);
            }
        }
    }
    for (at, l) in branches {
        a.patch(at, labels[l])?;
    }
    a.encoder().fill_tables(&tables, f, &labels)
}
