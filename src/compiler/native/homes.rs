//! Register homes for nonescaping scalars in the private x86-64 ABI.
//! Leaf functions own R8..R11. If no live code needs the process registers
//! or a saved context, R12..R14 can also survive nested calls.
use super::*;
use alloc::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub(super) struct Homes {
    slots: [usize; 4],
    first: u8,
    frame: usize,
    kinds: [Option<K>; 4],
    pub(super) frameless: bool,
}

impl Homes {
    pub fn available(m: &Module, live: &[bool]) -> bool {
        !m.funcs.iter().zip(live).any(|(f, &reachable)| {
            reachable
                && f.ops.iter().any(|op| {
                    matches!(
                        op,
                        Trap(
                            Sys::Argc
                                | Sys::Argv
                                | Sys::Env
                                | Sys::Shell
                                | Sys::Save
                                | Sys::Restore
                                | Sys::Context
                        )
                    )
                })
        })
    }
    pub fn get(&self, n: usize) -> Option<u8> {
        if self.first == 0 || n == 0 {
            return None;
        }
        self.slots
            .iter()
            .position(|&s| s == n)
            .map(|i| i as u8 + self.first)
    }
    fn preserved(&self) -> usize {
        if self.first != 12 {
            return 0;
        }
        self.slots.iter().take_while(|&&n| n != 0).count()
    }
}
impl Encoder {
    pub(super) fn prepare_homes(&mut self, f: &Function, frame: usize) {
        self.homes = Homes::default();
        if f.variadic || f.returns_record || f.frame == 0 || f.ops.len() < 5 {
            return;
        }
        // Volatile accesses keep their Addr/Volatile pair and are excluded
        // individually below. Other slots in the same function can be cached.
        let mut leaf = !self.cooperative && !f.volatile;
        let mut scores = BTreeMap::new();
        let mut bad = BTreeSet::new();
        for (i, &op) in f.ops.iter().enumerate() {
            let (slot, k, cost) = match op {
                Local(slot, k) | Save(slot, k) => (slot, k, 1usize),
                Update(slot, k, _) if k.size() >= 4 => (slot, k, 3),
                Addr(slot) if let Some((_, k)) = Self::local_destination(&f.ops[i + 1..]) => {
                    (slot, k, 1)
                }
                Addr(slot)
                | Update(slot, ..)
                | StackAlloc(slot)
                | StackFree(slot)
                | ZeroVla(slot)
                | Pair(_, slot) => {
                    bad.insert(slot);
                    continue;
                }
                Direct(..) | Call(..) => {
                    leaf = false;
                    continue;
                }
                Trap(_) | Atomic(_) | ThreadLocal | Memory(_) | Va => return,
                Label(_) if !f.volatile => {
                    let part = &f.ops[i..];
                    let n = patterns::ByteLoop::parse(part)
                        .map(|b| b.len)
                        .or_else(|| patterns::Counted::parse(part).map(|c| c.len));
                    if let Some(n) = n {
                        leaf = false;
                        for op in &part[..n] {
                            if let Local(s, _) | Addr(s) | Update(s, ..) = *op {
                                bad.insert(s);
                            }
                        }
                    }
                    continue;
                }
                _ => continue,
            };
            let (ty, score) = scores.entry(slot).or_insert((k, 0));
            if *ty != k || k.size() < 4 {
                bad.insert(slot);
            }
            *score += cost;
        }
        if !leaf && !self.spare {
            return;
        }
        let threshold = if leaf { 1 } else { 7 };
        let total = scores.len();
        let mut order = scores
            .into_iter()
            .filter(|(slot, (_, n))| *n >= threshold && !bad.contains(slot))
            .collect::<Vec<_>>();
        if order.is_empty() {
            return;
        }
        order.sort_unstable_by_key(|(slot, (_, n))| (core::cmp::Reverse(*n), *slot));
        self.homes.frameless =
            leaf && bad.is_empty() && total <= 4 && (f.params.is_empty() || self.register_params);
        self.homes.first = if leaf { 8 } else { 12 };
        self.homes.frame = frame;
        for (i, (slot, (k, _))) in order.into_iter().take(if leaf { 4 } else { 3 }).enumerate() {
            self.homes.slots[i] = slot;
            self.homes.kinds[i] = Some(k);
        }
    }
    pub(super) fn register_inputs(&mut self, n: usize) {
        for (i, &src) in super::expression::REGS.iter().enumerate().take(n) {
            let slot = 8 * (i + 1);
            if let Some(r) = self.homes.get(slot) {
                let k = self.homes.kinds[(r - self.homes.first) as usize].unwrap();
                self.load_ext(k, 4);
                self.raw(&[0xc0 | ((r & 7) << 3) | src]);
            } else if !self.homes.frameless {
                self.raw(&[0x48, 0x89]);
                self.frame_operand(slot, src);
            }
        }
    }
    pub(super) fn enter_homes(&mut self, f: &Function) {
        for i in 0..4 {
            let Some(k) = self.homes.kinds[i] else { break };
            let r = self.homes.first + i as u8;
            if self.homes.first == 12 {
                self.raw(&[0x41, 0x50 + (r & 7)]);
            }
            let slot = self.homes.slots[i];
            if !self.register_params && slot <= f.params.len() * 8 {
                self.load_ext(k, 4);
                self.frame_operand(slot, r & 7);
            }
        }
    }
    pub(super) fn xreturn(&mut self) {
        let n = self.homes.preserved();
        for i in 0..n {
            self.raw(&[0x4c, 0x8b]);
            self.frame_operand(self.incoming + self.homes.frame + 8 * (i + 1), 4 + i as u8);
        }
        if !self.homes.frameless {
            self.raw(&[0xc9]);
        }
        self.raw(&[0xc3]);
    }
    pub(super) fn set_home(&mut self, r: u8, k: K) {
        self.raw(match k {
            K::I => &[0x4c, 0x63],
            K::U | K::F => &[0x44, 0x8b],
            _ => &[0x4c, 0x8b],
        });
        self.raw(&[0xc0 | ((r & 7) << 3)]);
    }
    pub(super) fn update_home(&mut self, r: u8, k: K, x: i32) {
        let reg = r & 7;
        let prefix = if k.size() == 8 { 0x49 } else { 0x41 };
        if let Ok(n) = i8::try_from(x) {
            self.raw(&[prefix, 0x83, 0xc0 | reg, n as u8]);
        } else {
            self.raw(&[prefix, 0x81, 0xc0 | reg]);
            self.int(x);
        }
        if k == K::I {
            self.raw(&[0x4d, 0x63, 0xc0 | (reg * 9)]);
        }
    }
}
