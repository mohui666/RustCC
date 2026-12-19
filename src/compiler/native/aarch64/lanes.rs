//! AArch64 NEON array prefixes. Use only expression temporaries and
//! caller-saved vector registers. In particular no local home is borrowed by this emitter.
use super::super::lanes::{ACC, CONSTANT, Lanes, Plan, Term};
use super::*;
use crate::compiler::ir::Op;

impl Arm<'_> {
    fn lane_input(&mut self, op: Op, d: u32) {
        match op {
            Local(s, k) => self.mem(true, k, d, Self::FP, -(s as i64)),
            Global(g) => self.address(d, g, false),
            Addr(s) => self.frame_address(d, s),
            Kst(v) => self.imm(d, v),
            _ => unreachable!(),
        }
    }
    pub(super) fn neon_prefix(&mut self, p: &Lanes) {
        let Some(plan) = p.plan(true) else {
            return;
        };
        let Some(copies) = [4, 2]
            .into_iter()
            .find(|&n| usize::from(plan.temps) * n + p.constants.len() <= 20)
        else {
            return;
        };
        let copies = copies as u32;
        let mut skip = Vec::new();
        self.lane_input(Local(p.index, p.counter), 0);
        self.lane_input(p.end, 1);
        if !p.counter.unsigned() {
            self.emit(0xf100001f); // cmp x0,0
            skip.push(self.hole(0x5400000b)); // lt
        }
        self.emit(0xeb01001f); // cmp x0,x1
        skip.push(self.hole(if p.counter.unsigned() {
            0x54000002
        } else {
            0x5400000a
        }));
        let lanes = u32::from(p.lanes());
        let mask = logical_mask((0u64).wrapping_sub(u64::from(lanes)), false).unwrap();
        self.code(&[0xcb000021, 0xf2000021 | mask]); // remaining, rounded down
        skip.push(self.hole(0x54000000));
        let base = self.evaluation_base();
        for (i, &v) in p.arrays.iter().enumerate() {
            let d = base + i as u32;
            self.lane_input(v, d);
            self.emit(0x8b000000 | p.scale() << 10 | d << 5 | d);
            if i != 0 && p.reduce.is_none() {
                // Backward overlap, exact aliases and dependences between
                // entire blocks are safe. Keep shorter forward distances scalar.
                self.code(&[
                    0xcb000002 | d << 16 | base << 5,
                    0xd1000442,
                    0xf100005f | (copies * 16 - 1) << 10,
                ]);
                skip.push(self.hole(0x54000003));
            }
        }
        let size = p.element.size() as u32;
        for (i, &v) in p.constants.iter().enumerate() {
            self.lane_input(v, 2);
            let d = 31 - i as u32;
            self.emit(0x4e000c40 | size << 16 | d); // dup
        }
        let a = 4;
        if let Some((_, b)) = p.reduce {
            let init = if b == B::And { 0x4f07e7e0 } else { 0x4f00e400 };
            for j in 0..copies {
                self.emit(init | (a + j));
            }
        }
        self.emit(0x8b010000); // first scalar index
        // Predecrement to combine the trip count and loop test. The
        // remainder is always a multiple of one vector.
        let count = lanes * copies;
        let next = 0xf1000021 | count << 10;
        self.emit(next);
        let small = self.hole(0x54000003);
        let start = self.pos();
        self.lane_group(p, &plan, copies);
        self.emit(next);
        self.back(0x54000002, start);
        if let Some((_, b)) = p.reduce {
            let mut n = copies;
            while n > 1 {
                n /= 2;
                for j in 0..n {
                    let dst = a + j;
                    self.emit(p.neon_op(b) | (dst + n) << 16 | dst << 5 | dst);
                }
            }
        }
        self.here(small);
        self.emit(0xb1000021 | count << 10);
        let done = self.hole(0x54000000);
        let start = self.pos();
        self.lane_group(p, &plan, 1);
        self.emit(0xf1000021 | lanes << 10);
        self.back(0x54000001, start);
        self.here(done);
        self.mem(false, p.counter, 0, Self::FP, -(p.index as i64));
        if let Some((slot, b)) = p.reduce {
            if b == B::Add {
                self.emit((if size == 4 { 0x4eb1b800 } else { 0x5ef1b800 }) | a << 5 | a);
            } else {
                for dist in [8, 4].into_iter().take(if size == 8 { 1 } else { 2 }) {
                    self.emit(0x6e000000 | a << 16 | dist << 11 | a << 5); // ext
                    self.emit(p.neon_op(b) | a << 5 | a);
                }
            }
            self.emit(0x9e660000 | a << 5);
            self.lane_input(Local(slot, p.element), 1);
            self.emit(match b {
                B::Add => 0x8b010000,
                B::Xor => 0xca010000,
                B::And => 0x8a010000,
                B::Or => 0xaa010000,
                _ => unreachable!(),
            });
            self.mem(false, p.element, 0, Self::FP, -(slot as i64));
        }
        for at in skip {
            self.here(at);
        }
    }
}

impl Lanes {
    fn neon_op(&self, b: B) -> u32 {
        if self.element.real() {
            let f = match b {
                B::Add => 0x4e20d400,
                B::Sub => 0x4ea0d400,
                B::Mul => 0x6e20dc00,
                B::Div => 0x6e20fc00,
                _ => unreachable!(),
            };
            return f | u32::from(self.element == K::D) << 22;
        }
        let size = self.scale() << 22;
        match b {
            B::Add => 0x4e208400 | size,
            B::Sub => 0x6e208400 | size,
            B::Mul => 0x4e209c00 | size,
            B::And => 0x4e201c00,
            B::Xor => 0x6e201c00,
            B::Or => 0x4ea01c00,
            _ => unreachable!(),
        }
    }
}
impl Arm<'_> {
    fn lane_transfer(&mut self, load: bool, base: u32, r: u32, n: u32, advance: bool) {
        let read = u32::from(load) << 22;
        if n == 1 {
            let code = if advance { 0x3c810400 } else { 0x3d800000 };
            self.emit(code | read | base << 5 | r);
            return;
        }
        let pair = read | base << 5;
        // Visit the high pair first, then advance once for the block.
        if n == 4 {
            self.emit(0xad010000 | pair | (r + 3) << 10 | (r + 2));
        }
        let mode = if advance {
            0xac800000 | n << 15
        } else {
            0xad000000
        };
        self.emit(mode | pair | (r + 1) << 10 | r);
    }

    fn lane_group(&mut self, p: &Lanes, plan: &Plan, n: u32) {
        let base = self.evaluation_base();
        // v4..v7 hold independent accumulators. Leave v8..v15 intact.
        let reg = |v: u8, j: u32| match v {
            ACC => 4 + j,
            CONSTANT.. => 31 - u32::from(v - CONSTANT),
            _ => {
                let r = u32::from(v) * n + j;
                if r < 4 { r } else { r + 12 }
            }
        };
        for &(r, op) in &plan.code {
            if let Term::Read(i) = op {
                self.lane_transfer(
                    true,
                    base + u32::from(i),
                    reg(r, 0),
                    n,
                    i != 0 || p.reduce.is_some(),
                );
                continue;
            }
            for j in 0..n {
                let d = reg(r, j);
                match op {
                    Term::MultiplyAdd(b, z, x, y) => {
                        let lhs = reg(z, j);
                        if lhs != d {
                            self.emit(0x4ea01c00 | lhs << 16 | lhs << 5 | d);
                        }
                        let mla = 0x4e209400 | p.scale() << 22 | u32::from(b == B::Sub) << 29;
                        self.emit(mla | reg(y, j) << 16 | reg(x, j) << 5 | d);
                    }
                    Term::Binary(b, x, y) => {
                        self.emit(p.neon_op(b) | reg(y, j) << 16 | reg(x, j) << 5 | d)
                    }
                    Term::Shift(b, k, shift, x) => {
                        let bits = p.element.size() as u32 * 8;
                        let opcode = if b == B::Shl {
                            0x4f005400 | (bits + u32::from(shift)) << 16
                        } else {
                            0x4f000400
                                | u32::from(k.unsigned()) << 29
                                | (bits * 2 - u32::from(shift)) << 16
                        };
                        self.emit(opcode | reg(x, j) << 5 | d);
                    }
                    _ => unreachable!(),
                }
            }
        }
        if p.reduce.is_none() {
            self.lane_transfer(false, base, reg(plan.result, 0), n, true);
        }
    }
}
