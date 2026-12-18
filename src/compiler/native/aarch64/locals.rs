//! Keep frequently reused scalars and global addresses in x24..x28.
//! These registers survive C calls. The five spare words of jmp_buf
//! carry the same state over a non-local jump.
use super::*;
use crate::compiler::ir::Op;
use alloc::collections::BTreeMap;

pub(super) const FIRST: u32 = 24;
pub(super) const COUNT: usize = 5;

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
enum Input {
    Slot(usize),
    GlobalAddress(usize),
}

#[derive(Default)]
pub(super) struct Locals {
    registers: Vec<Input>,
    base: usize,
}

impl Locals {
    fn select(f: &Function, base: usize) -> Self {
        use Input::*;
        if f.labels == 0 || f.ops.len() < 10 {
            return Self::default();
        }
        let mut labels = vec![usize::MAX; f.labels];
        let mut ranges = Vec::new();
        for (i, &op) in f.ops.iter().enumerate() {
            match op {
                Op::Label(l) => labels[l] = i,
                Op::Jump(l) | Op::Jz(l) if labels[l] < i => ranges.push(labels[l]..i),
                _ => {}
            }
        }
        if ranges.is_empty() {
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
            if i < end {
                *cost.entry(key).or_default() += value;
            }
        }
        let mut scored = cost
            .into_iter()
            .filter(|(input, n)| *n >= 3 && !excluded.contains(input))
            .collect::<Vec<_>>();
        scored.sort_by_key(|&(_, n)| core::cmp::Reverse(n));
        Self {
            registers: scored.into_iter().take(COUNT).map(|(i, _)| i).collect(),
            base,
        }
    }
    fn lookup(&self, input: Input) -> Option<u32> {
        self.registers
            .iter()
            .position(|&i| i == input)
            .map(|i| i as u32 + FIRST)
    }
    pub(super) fn address(&self, n: usize) -> Option<u32> {
        self.lookup(Input::GlobalAddress(n))
    }
    pub(super) fn slot(&self, n: usize) -> Option<u32> {
        self.lookup(Input::Slot(n))
    }
}

impl Arm<'_> {
    pub(super) fn save_locals(&mut self, f: &Function, base: usize) {
        self.locals = Locals::select(f, base);
        let count = self.locals.registers.len();
        self.add(31, 31, -((base + (count * 8).next_multiple_of(16)) as i64));
        self.preserve(false);
        for i in 0..count {
            if let Input::GlobalAddress(n) = self.locals.registers[i] {
                self.raw_address(FIRST + i as u32, n, false);
            }
        }
    }
    pub(super) fn preserve(&mut self, restore: bool) {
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
