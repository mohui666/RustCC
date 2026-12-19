//! Small leaf functions can borrow x10..x15 from the evaluation stack.
//! Other functions keep frequently reused scalars and global addresses
//! in x24..x28. These registers survive C calls. The five spare words of
//! jmp_buf carry the same state over a non-local jump.
use super::*;
use crate::compiler::ir::Op;
use alloc::collections::BTreeMap;

pub(super) const FIRST: u32 = 24;
pub(super) const COUNT: usize = 5;

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
enum Input {
    Frame,
    Slot(usize),
    GlobalAddress(usize),
}

#[derive(Default)]
pub(super) struct Locals {
    registers: Vec<Input>,
    base: usize,
    pub(super) leaf: bool,
    pub(super) frameless: bool,
    narrow: [Option<K>; 6],
}

impl Locals {
    fn select(f: &Function, base: usize, direct: bool) -> Self {
        use Input::*;
        let mut labels = vec![usize::MAX; f.labels];
        let mut ranges = Vec::new();
        let mut leaf = !f.volatile && !f.variadic && !f.returns_record;
        for (i, &op) in f.ops.iter().enumerate() {
            match op {
                Op::Label(l) => labels[l] = i,
                Op::Call(..)
                | Op::Direct(..)
                | Op::Trap(_)
                | Op::Atomic(_)
                | Op::ThreadLocal
                | Op::StackAlloc(_)
                | Op::StackFree(_)
                | Op::ZeroVla(_)
                | Op::Va
                | Op::Memory(_)
                | Op::Copy(_)
                | Op::RetCopy(_)
                | Op::Clear(_) => leaf = false,
                Op::Jump(l) | Op::Jz(l) if labels[l] < i => ranges.push(labels[l]..i),
                _ => {}
            }
        }
        if leaf && !ranges.is_empty() {
            // Counted kernels own all caller-saved registers.
            use super::super::patterns::{ByteLoop, Counted};
            leaf = !f.ops.iter().enumerate().any(|(i, op)| {
                matches!(op, Op::Label(_))
                    && (ByteLoop::parse(&f.ops[i..]).is_some()
                        || Counted::parse(&f.ops[i..]).is_some())
            });
        }
        if !leaf && f.ops.len() < 10 {
            return Self::default();
        }
        let mut cost = BTreeMap::<Input, usize>::new();
        // A slot must never escape, even outside the loop. A standalone
        // assignment is allowed only if stack lowering folds that address.
        let mut excluded = alloc::collections::BTreeSet::new();
        let mut start = 0;
        let mut end = 0;
        ranges.sort_unstable_by_key(|r| r.start);
        for (i, &op) in f.ops.iter().enumerate() {
            while start < ranges.len() && ranges[start].start <= i {
                end = end.max(ranges[start].end);
                start += 1;
            }
            let (key, value) = match op {
                Op::Local(n, _) => (Slot(n), 1),
                Op::Update(n, ..) => (Slot(n), 2),
                Op::Global(n) => (GlobalAddress(n), 2),
                Op::Addr(n) if Encoder::local_destination(&f.ops[i + 1..]).is_some() => {
                    (Slot(n), 1)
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
            *cost.entry(key).or_default() += value * if i < end { 4 } else { 1 };
        }
        if !leaf && base > 256 {
            // One materialized base makes large negative FP displacements
            // positive scaled immediates. Save it with the other locals.
            cost.insert(Frame, usize::MAX);
        }
        let slots = cost.keys().filter(|v| matches!(v, Slot(_))).count();
        let mut scored = cost
            .into_iter()
            .filter(|&(key, n)| {
                !excluded.contains(&key)
                    && n >= match (leaf, key) {
                        (true, Slot(_)) => 1,
                        (true, GlobalAddress(_)) => 4,
                        (true, Frame) => unreachable!(),
                        (false, _) => 6,
                    }
            })
            .collect::<Vec<_>>();
        scored.sort_by_key(|&(key, n)| {
            core::cmp::Reverse((leaf && slots <= 6 && matches!(key, Slot(_)), n))
        });
        let mut locals = Self {
            registers: scored
                .into_iter()
                .take(if leaf { 6 } else { COUNT })
                .map(|(i, _)| i)
                .collect(),
            base,
            leaf,
            frameless: false,
            narrow: [None; 6],
        };
        let mut mixed = [false; 6];
        for op in &f.ops {
            if let Op::Local(n, k) | Op::Update(n, k, _) = *op
                && let Some(r) = locals.slot(n)
            {
                let j = (r - locals.first()) as usize;
                if locals.narrow[j].get_or_insert(k) != &k {
                    mixed[j] = true;
                }
            }
        }
        for (i, different) in mixed.into_iter().enumerate() {
            if different {
                locals.narrow[i] = None;
            }
        }
        locals.frameless = leaf
            && excluded.is_empty()
            && slots <= 6
            && (f.params == 0 || direct && (1..=f.params).all(|i| locals.slot(i * 8).is_some()));
        locals
    }
    fn first(&self) -> u32 {
        if self.leaf { 10 } else { FIRST }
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
            .then_some((FIRST, adjusted))
    }
    pub(super) fn address(&self, n: usize) -> Option<u32> {
        self.lookup(Input::GlobalAddress(n))
    }
    pub(super) fn kind(&self, reg: u32) -> Option<K> {
        self.narrow[(reg - self.first()) as usize]
    }
    pub(super) fn slot(&self, n: usize) -> Option<u32> {
        self.lookup(Input::Slot(n))
    }
}

impl Arm<'_> {
    pub(super) fn save_locals(&mut self, f: &Function, base: usize) {
        self.locals = Locals::select(f, base, self.e.register_params);
        let count = self.locals.registers.len();
        if !self.locals.frameless {
            self.code(&[0xa9bf7bfd, 0x910003fd]);
            let extra = if self.locals.leaf {
                0
            } else {
                (count * 8).next_multiple_of(16)
            };
            self.add(31, 31, -((base + extra) as i64));
            self.preserve(false);
        }
        if self.locals.registers.first() == Some(&Input::Frame) {
            self.add(FIRST, 29, -(base as i64));
        }
        for i in 0..count {
            if let Input::GlobalAddress(n) = self.locals.registers[i] {
                self.raw_address(self.locals.first() + i as u32, n, false);
            }
        }
    }
    pub(super) fn preserve(&mut self, restore: bool) {
        if self.locals.leaf {
            return;
        }
        let mut i = 0;
        while i < self.locals.registers.len() {
            let n = self.locals.base + 8 * i;
            let r = FIRST + i as u32;
            if i + 1 < self.locals.registers.len() && n + 16 <= 512 {
                let pair = if restore { 0xa9400000 } else { 0xa9000000 };
                let offset = (128 - ((n + 16) as u32 / 8)) & 127;
                self.emit(pair | offset << 15 | (r + 1) << 10 | 29 << 5 | r);
                i += 2;
            } else {
                self.mem(restore, K::UL, r, 29, -((n + self.e.incoming + 8) as i64));
                i += 1;
            }
        }
    }
}
