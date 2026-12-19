//! Small leaf functions can borrow x10..x15 from the evaluation stack.
//! Other functions use x24..x28, which survive C calls and fit the
//! five spare words of jmp_buf. In whole images with native threads,
//! x20..x23 can also hold locals across calls.
use super::*;
use crate::compiler::ir::Op;
use alloc::collections::BTreeMap;

pub(super) const FIRST: u32 = 24;
pub(super) const COUNT: usize = 5;
// Nonleaf functions save the link register in their prologue. The
// call-site liveness masks protect its temporary value just like x3 and
// x10..x15. Inline kernels and system calls use their own register sets.
pub(super) const TEMP: [u32; 8] = [10, 11, 12, 13, 14, 15, 3, 30];
const EXTRA: u32 = 20;
const EXTENDED: usize = COUNT + (FIRST - EXTRA) as usize;

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
enum Input {
    Frame,
    Slot(usize),
    GlobalAddress(usize),
    Literal(i64),
    Preserve,
}

#[derive(Default)]
pub(super) struct Locals {
    registers: Vec<Input>,
    base: usize,
    pub(super) leaf: bool,
    pub(super) frameless: bool,
    pub(super) adjust: Option<usize>,
    extended: bool,
    narrow: [Option<K>; EXTENDED],
    pub(super) scratch: Vec<(usize, Option<K>)>,
    pub(super) call_spills: Vec<(usize, [u8; 2])>,
}

impl Locals {
    fn select(f: &Function, base: usize, direct: bool, extended: bool) -> Self {
        use Input::*;
        // setjmp only saves x24..x28. A function receiving a nonlocal
        // return must not depend on x20..x23 at the continuation. Keep
        // its caller's values in the ordinary frame throughout its life.
        if extended && f.ops.contains(&Op::Trap(Sys::Save)) {
            return Self {
                registers: vec![Preserve; (FIRST - EXTRA) as usize],
                base,
                extended,
                ..Self::default()
            };
        }
        // Volatile accesses keep their address and marker. Exclude
        // those slots below while unrelated scalars can use registers.
        let mut leaf = !f.variadic && !f.returns_record;
        let mut scratch = leaf;
        for &op in &f.ops {
            match op {
                Op::Call(..) | Op::Direct(..) => leaf = false,
                Op::Copy(n) | Op::Clear(n) if n <= FIXED_BYTES => {}
                Op::Trap(_)
                | Op::Atomic(_)
                | Op::ThreadLocal
                | Op::StackAlloc(_)
                | Op::StackFree(_)
                | Op::ZeroVla(_)
                | Op::Va
                | Op::Memory(_)
                | Op::Copy(_)
                | Op::RetCopy(_)
                | Op::Clear(_) => {
                    leaf = false;
                    scratch = false;
                }
                _ => {}
            }
        }
        if scratch && f.labels != 0 {
            // Counted kernels own all caller-saved registers.
            use super::super::patterns::{ByteLoop, Counted};
            scratch = !f.ops.iter().enumerate().any(|(i, op)| {
                matches!(op, Op::Label(_))
                    && (ByteLoop::parse(&f.ops[i..]).is_some()
                        || Counted::parse(&f.ops[i..]).is_some())
            });
        }
        leaf &= scratch;
        if !leaf && f.ops.len() < 10 {
            return Self::default();
        }
        #[derive(Default)]
        struct Candidate {
            score: usize,
            kind: Option<K>,
            written: Option<K>,
            mixed: bool,
        }
        let mut cost = BTreeMap::<Input, Candidate>::new();
        // A slot must never escape, even outside the loop. A standalone
        // assignment is allowed only if stack lowering folds that address.
        let mut excluded = alloc::collections::BTreeSet::new();
        let mut weights = super::super::slots::Weights::new(f);
        for (i, &op) in f.ops.iter().enumerate() {
            let weight = weights.visit(i, op);
            // Only keep a loop invariant if it would require materializing
            // a constant in the loop. Variables take priority over literals.
            if weights.in_loop(i) {
                match op {
                    Op::Kst(v)
                        if let Some(&Op::Bin(b @ (B::Div | B::Rem), k)) = f.ops.get(i + 1) =>
                    {
                        if let Some(p) = division::Reciprocal::new(k, v) {
                            cost.entry(Literal(reciprocal_factor(p, b)))
                                .or_default()
                                .score += if p.word { 8 } else { 16 };
                            if b == B::Rem && shifted_remainder(p.magnitude).is_none() {
                                cost.entry(Literal(p.magnitude as i64)).or_default().score += 4;
                            }
                        }
                    }
                    Op::Kst(v) if v.unsigned_abs() >= 4096 => {
                        cost.entry(Literal(v)).or_default().score +=
                            if v.unsigned_abs() >= 65536 { 8 } else { 4 };
                    }
                    Op::Immediate(B::Mul, k, n)
                        if !k.real()
                            && n.unsigned_abs() > 1
                            && !n.unsigned_abs().is_power_of_two()
                            && !n.abs_diff(1).is_power_of_two() =>
                    {
                        cost.entry(Literal(n as i64)).or_default().score +=
                            if n.unsigned_abs() >= 65536 { 8 } else { 4 };
                    }
                    _ => {}
                }
            }
            let (key, value, kind) = match op {
                Op::Local(n, k) | Op::Save(n, k) => (Slot(n), 1, Some(k)),
                Op::Update(n, k, _) => (Slot(n), 2, Some(k)),
                Op::Global(n) => (GlobalAddress(n), 2, None),
                Op::Addr(n) if let Some((_, k)) = Encoder::local_destination(&f.ops[i + 1..]) => {
                    (Slot(n), 1, Some(k))
                }
                Op::Addr(n)
                | Op::StackAlloc(n)
                | Op::StackFree(n)
                | Op::ZeroVla(n)
                | Op::Pair(_, n) => {
                    excluded.insert(Slot(n));
                    continue;
                }
                _ => continue,
            };
            let candidate = cost.entry(key).or_default();
            if candidate.score == 0 && direct && matches!(key,Slot(slot) if slot<=f.params.len()*8)
            {
                candidate.score += 1;
            }
            candidate.score += value * weight;
            if let Some(k) = kind {
                let first = *candidate.kind.get_or_insert(k);
                // A narrow write through a character alias must leave
                // the rest of a wider object untouched.
                if first.size() != k.size() {
                    excluded.insert(key);
                }
                // A read with another signedness only needs a conversion
                // on that read. Track the common extension of *writers*
                // (also used for the incoming parameter, if present).
                if !matches!(op, Op::Local(..)) {
                    let prior = *candidate.written.get_or_insert(k);
                    candidate.mixed |= !super::super::slots::same_scalar(prior, k);
                }
            }
        }
        if !leaf && base > 256 {
            // One materialized base makes large negative FP displacements
            // positive scaled immediates. Save it with the other locals.
            cost.entry(Frame).or_default().score = usize::MAX;
        }
        let slots = cost.keys().filter(|v| matches!(v, Slot(_))).count();
        let mut scored = cost
            .into_iter()
            .filter(|(key, candidate)| {
                let key = *key;
                let n = candidate.score;
                !excluded.contains(&key)
                    && n >= match (leaf, key) {
                        (true, Slot(_)) => 1,
                        (true, GlobalAddress(_) | Literal(_)) => 4,
                        (true, Frame | Preserve) => unreachable!(),
                        (false, Slot(_)) if scratch => 2,
                        (false, _) => 3,
                    }
            })
            .collect::<Vec<_>>();
        scored.sort_by_key(|(key, c)| {
            core::cmp::Reverse((
                !matches!(key, Literal(_)),
                leaf && slots <= 6 && matches!(key, Slot(_)),
                c.score,
            ))
        });
        let limit = if leaf {
            6
        } else if extended {
            EXTENDED
        } else {
            COUNT
        };
        let mut locals = Self {
            registers: Vec::with_capacity(scored.len().min(limit)),
            base,
            leaf,
            frameless: false,
            adjust: None,
            extended,
            narrow: [None; EXTENDED],
            scratch: Vec::new(),
            call_spills: Vec::new(),
        };
        let calls = super::super::slots::CallSites::new(
            f,
            scored.iter().map(|(key, _)| match key {
                Slot(s) => Some(*s),
                _ => None,
            }),
            leaf,
            scratch,
        );
        let plan = if leaf {
            super::super::slots::Plan::default()
        } else {
            calls.plan(
                scored.iter().map(|(key, c)| {
                    let score = match key {
                        Frame => usize::MAX / 2,
                        Literal(_) => 3,
                        _ => c.score,
                    };
                    (score, matches!(key, Slot(_)))
                }),
                limit,
                TEMP.len(),
                2,
                |pc| weights.at_call(pc),
            )
        };
        let mut regs = [0u8; 64];
        for (i, (key, c)) in scored.into_iter().take(64).enumerate() {
            let kind = if c.mixed { None } else { c.written.or(c.kind) };
            if let Slot(s) = key
                && plan.temporary & (1u64 << i) != 0
            {
                regs[i] = 1 << locals.scratch.len();
                locals.scratch.push((s, kind));
            } else if (leaf && i < limit) || plan.preserved & (1u64 << i) != 0 {
                locals.narrow[locals.registers.len()] = kind;
                locals.registers.push(key);
            }
        }
        locals.call_spills = calls.spills(&regs);
        locals.frameless = leaf
            && excluded.is_empty()
            && slots <= 6
            && (f.params.is_empty()
                || direct && (1..=f.params.len()).all(|i| locals.slot(i * 8).is_some()));
        // A frameless direct leaf has no calls, and every argument is
        // already resident in x4..x9. Give parameters their incoming homes
        // and evaluate expressions in x10..x15 instead of copying all of them.
        if locals.frameless {
            for i in 0..f.params.len() {
                let index = locals
                    .registers
                    .iter()
                    .position(|&x| x == Slot(8 * (i + 1)))
                    .unwrap();
                locals.registers.swap(i, index);
                locals.narrow.swap(i, index);
            }
        }
        locals
    }
    fn first(&self) -> u32 {
        if self.frameless {
            Arm::FIRST
        } else if self.leaf {
            10
        } else if self.extended {
            EXTRA
        } else {
            FIRST
        }
    }
    fn lookup(&self, input: Input) -> Option<u32> {
        self.registers
            .iter()
            .position(|&i| i == input)
            .map(|i| i as u32 + self.first())
    }
    pub(super) fn frame(&self, off: i64) -> Option<(u32, i64)> {
        let adjusted = off + self.base as i64;
        (off < -256 && adjusted >= 0 && self.registers.first() == Some(&Input::Frame))
            .then_some((self.first(), adjusted))
    }
    pub(super) fn literal(&self, n: i64) -> Option<u32> {
        self.lookup(Input::Literal(n))
    }
    pub(super) fn address(&self, n: usize) -> Option<u32> {
        self.lookup(Input::GlobalAddress(n))
    }
    pub(super) fn kind(&self, reg: u32) -> Option<K> {
        if !self.leaf
            && let Some(i) = TEMP.iter().position(|&r| r == reg)
        {
            return self.scratch[i].1;
        }
        self.narrow[(reg - self.first()) as usize]
    }
    pub(super) fn slot(&self, n: usize) -> Option<u32> {
        self.lookup(Input::Slot(n)).or_else(|| {
            self.scratch
                .iter()
                .position(|(s, _)| *s == n)
                .map(|i| TEMP[i])
        })
    }
}

impl Arm<'_> {
    pub(super) fn save_locals(&mut self, f: &Function, base: usize) {
        self.locals = Locals::select(f, base, self.e.register_params, self.e.spare);
        let count = self.locals.registers.len();
        if !self.locals.frameless {
            self.code(&[0xa9bf7bfd, 0x910003fd]);
            let extra = if self.locals.leaf {
                0
            } else {
                (count * 8).next_multiple_of(16)
            };
            let size = base + extra;
            let limit = if count.is_multiple_of(2) { 496 } else { 240 };
            if (size == 0 || extra != 0 && size <= limit)
                && !f
                    .ops
                    .iter()
                    .any(|op| matches!(op, Op::StackAlloc(_) | Op::StackFree(_) | Op::Trap(_)))
            {
                self.locals.adjust = Some(size);
            } else {
                self.add(31, 31, -(size as i64));
            }
            self.preserve(false);
        }
        if self.locals.registers.first() == Some(&Input::Frame) {
            self.add(self.locals.first(), 29, -(base as i64));
        }
        for i in 0..count {
            if let Input::Literal(v) = self.locals.registers[i] {
                self.imm(self.locals.first() + i as u32, v);
            } else if let Input::GlobalAddress(n) = self.locals.registers[i] {
                self.raw_address(self.locals.first() + i as u32, n, false);
            }
        }
    }
    // At a normal return the evaluation stack is balanced. For a fixed,
    // small frame, the bottom save can also reserve and release its space.
    // A single saved register occupies the bottom of the padded pair.
    fn bottom(&mut self, restore: bool) -> usize {
        let n = self.locals.registers.len();
        let Some(bytes) = self.locals.adjust else {
            return n;
        };
        if bytes == 0 {
            return n;
        }
        let off = if restore {
            bytes as u32
        } else {
            0u32.wrapping_sub(bytes as u32)
        };
        let prefix = (n - 1) & !1;
        let r = self.locals.first() + prefix as u32;
        if n == prefix + 1 {
            let inst = if restore { 0xf8400400 } else { 0xf8000c00 };
            self.emit(inst | (off & 511) << 12 | 31 << 5 | r);
        } else {
            let inst = if restore { 0xa8c00000 } else { 0xa9800000 };
            self.emit(inst | ((off >> 3) & 127) << 15 | (r + 1) << 10 | 31 << 5 | r);
        }
        prefix
    }

    pub(super) fn preserve(&mut self, restore: bool) {
        if self.locals.leaf {
            return;
        }
        let count = self.locals.registers.len();
        let end = if !restore {
            self.bottom(false)
        } else if self.locals.adjust.is_some_and(|n| n != 0) {
            (count - 1) & !1
        } else {
            count
        };
        let mut i = 0;
        while i < end {
            let n = self.locals.base + 8 * i;
            let r = self.locals.first() + i as u32;
            if i + 1 < end && n + 16 <= 512 {
                let pair = if restore { 0xa9400000 } else { 0xa9000000 };
                let offset = (128 - ((n + 16) as u32 / 8)) & 127;
                self.emit(pair | offset << 15 | (r + 1) << 10 | 29 << 5 | r);
                i += 2;
            } else {
                self.mem(restore, K::UL, r, 29, -((n + self.e.incoming + 8) as i64));
                i += 1;
            }
        }
        if restore {
            self.bottom(true);
        }
    }
}
