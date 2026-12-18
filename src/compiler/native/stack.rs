//! Shared lowering for register machines with 16-byte evaluation slots.
//! Cache the top values within each basic block. Flush in source order
//! at control-flow boundaries, calls and stack adjustments.
use super::super::ir::Op;
use super::*;
pub(super) trait Machine {
    const FP: u32;
    const SP: u32;
    const DISCARD: u32;
    /// First of three consecutive scratch registers for arguments and results.
    const ARG: u32;
    const FIRST: u32;
    const COUNT: u32;
    fn pos(&self) -> usize;
    fn encoder(&mut self) -> &mut Encoder;
    fn dispatch(&mut self, x: u32, t: &JumpTable) -> usize;
    fn mov(&mut self, to: u32, from: u32);
    fn imm(&mut self, r: u32, val: i64);
    fn add(&mut self, to: u32, from: u32, n: i64);
    fn push(&mut self, r: u32);
    fn pop(&mut self, r: u32);
    fn address(&mut self, reg: u32, index: usize, func: bool);
    fn call(&mut self, target: Option<usize>, n: usize);
    fn normalize(&mut self, k: K, r: u32);
    fn cast(&mut self, a: K, b: K);
    fn immediate(&mut self, op: B, k: K, n: i32, d: u32, x: u32);
    fn prologue(&mut self, f: &Function) -> usize;
    fn ret(&mut self);
    fn mem(&mut self, load: bool, k: K, r: u32, base: u32, off: i64);
    fn counted(&mut self, _ops: &[Op]) -> Option<usize> {
        None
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
    fn nonzero(&mut self, x: u32);
    fn compare(&mut self, b: B, k: K, x: u32, y: u32);
    fn bin(&mut self, b: B, k: K, d: u32, x: u32, y: u32);
    fn clz(&mut self, d: u32, x: u32);
    fn sqrt(&mut self, d: u32, x: u32);
}

#[derive(Default)]
struct Values(u32);
impl Values {
    fn flush<M: Machine>(&mut self, a: &mut M) {
        for i in 0..self.0 {
            a.push(i + M::FIRST);
        }
        self.0 = 0;
    }
    fn next<M: Machine>(&mut self, a: &mut M) -> u32 {
        if self.0 == M::COUNT {
            self.flush(a);
        }
        self.0 += 1;
        self.0 + M::FIRST - 1
    }
    fn take<M: Machine>(&mut self, a: &mut M, fallback: u32) -> u32 {
        if self.0 == 0 {
            a.pop(fallback);
            fallback
        } else {
            self.0 -= 1;
            self.0 + M::FIRST
        }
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

pub(super) fn function<M: Machine>(mut a: M, f: &Function) -> Result<()> {
    let (r0, r1, r2) = (M::ARG, M::ARG + 1, M::ARG + 2);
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
            a.mem(false, k, x, M::FP, -(slot as i64));
            destination = None;
            pc += 2;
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
            Kst(v) => {
                let d = values.next(&mut a);
                a.imm(d, v);
            }
            Addr(n) => {
                if destination.is_none()
                    && let Some((off, k)) = Encoder::local_destination(&f.ops[pc..])
                {
                    destination = Some((pc + off, n, k));
                } else {
                    let d = values.next(&mut a);
                    a.add(d, M::FP, -(n as i64));
                }
            }
            Global(off) | Func(off) => {
                let d = values.next(&mut a);
                a.address(d, off, matches!(op, Func(_)));
            }
            Local(slot, k) => {
                let d = values.next(&mut a);
                a.mem(true, k, d, M::FP, -(slot as i64));
            }
            Load(k) => {
                let p = values.take(&mut a, r0);
                let d = values.next(&mut a);
                a.mem(true, k, d, p, 0);
            }
            Store(k) => {
                let x = values.take(&mut a, r0);
                let p = values.take(&mut a, r1);
                a.mem(false, k, x, p, 0);
                if matches!(f.ops.get(pc), Some(Pop)) {
                    pc += 1;
                } else {
                    a.normalize(k, x);
                    values.save(&mut a, x);
                }
            }
            Pair(k, slot) => {
                let y = values.take(&mut a, r2);
                let x = values.take(&mut a, r1);
                a.add(r0, M::FP, -(slot as i64));
                a.mem(false, k, x, r0, 0);
                a.mem(false, k, y, r0, k.size() as i64);
                values.save(&mut a, r0);
            }
            Offset(n) => {
                let x = values.take(&mut a, r0);
                let d = values.next(&mut a);
                a.add(d, x, n);
            }
            Dup => {
                let d = values.next(&mut a);
                if d == M::FIRST {
                    a.mem(true, K::UL, d, M::SP, 0)
                } else {
                    a.mov(d, d - 1)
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
                        a.normalize(to, x);
                        values.save(&mut a, x);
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
                let d = values.next(&mut a);
                a.sqrt(d, x);
            }
            Bin(b, k) => {
                let y = values.take(&mut a, r1);
                let x = values.take(&mut a, r0);
                if b.comparison()
                    && let Some(&Jz(l)) = f.ops.get(pc)
                {
                    values.flush(&mut a);
                    a.compare(b, k, x, y);
                    branches.push((a.jump(), l));
                    pc += 1;
                } else {
                    let d = values.next(&mut a);
                    a.bin(b, k, d, x, y);
                }
            }
            Immediate(b, k, n) => {
                let x = values.take(&mut a, r0);
                let d = values.next(&mut a);
                a.immediate(b, k, n, d, x);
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
                branches.push((a.dispatch(x, t), t.fallback));
                tables.push((a.encoder().reserve_table(t), id));
            }
            Jump(l) | Jz(l) => {
                if matches!(op, Jz(_)) {
                    let x = values.take(&mut a, r0);
                    values.flush(&mut a);
                    a.nonzero(x);
                } else {
                    values.flush(&mut a);
                }
                branches.push((a.jump(), l));
            }
            Direct(_, n) | Call(n) => {
                values.flush(&mut a);
                let id = if let Direct(id, _) = op {
                    Some(id)
                } else {
                    None
                };
                a.call(id, n as usize);
                values.save(&mut a, r0);
            }
            Va => {
                let d = values.next(&mut a);
                a.mem(true, K::UL, d, M::FP, -(size as i64));
            }
            Ret => {
                let x = values.take(&mut a, r0);
                a.mov(r0, x);
                a.ret();
                values.0 = 0;
            }
            RetCopy(n) | Copy(n) => {
                values.argument(&mut a, r1);
                let ret = matches!(op, RetCopy(_));
                if ret {
                    a.mem(true, K::UL, r0, M::FP, 16);
                } else {
                    values.argument(&mut a, r0);
                }
                values.flush(&mut a);
                a.imm(r2, n as i64);
                a.move_bytes(false);
                if ret {
                    a.ret()
                } else {
                    values.save(&mut a, r0)
                }
            }
            Clear(n) => {
                values.argument(&mut a, r0);
                values.flush(&mut a);
                a.imm(r1, 0);
                a.imm(r2, n as i64);
                a.move_bytes(true);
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
