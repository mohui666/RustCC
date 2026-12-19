//! Private x86-64 expression registers hold the index, vector limit
//! and up to three array bases. SSE2 is sufficient on every target.
use super::*;

const BASES: [u8; 3] = [2, 6, 7]; // RDX, RSI, RDI
fn regs(x: u8, y: u8) -> u8 {
    0xc0 | x << 3 | y
}

impl Encoder {
    fn vector_save(&mut self, slot: usize, k: K) {
        if let Some(reg) = self.homes.get(slot) {
            self.set_home(reg, k);
        } else {
            self.width_prefix(k);
            self.raw(&[0x89]);
            self.frame_offset(slot);
        }
    }
    pub(in super::super) fn lane_prefix(&mut self, f: &Function, pc: usize) {
        let Some(p) = Lanes::parse(f, pc) else { return };
        let Some(plan) = p.plan(false) else {
            return;
        };
        let mut temps = 0;
        for &(_, op) in &plan.code {
            match op {
                Term::Binary(B::Mul, ..) if p.element.size() == 1 => return,
                Term::Binary(B::Mul, ..) if p.element.size() == 4 && !p.element.real() => temps = 2,
                Term::Shift(b, k, ..) if k.size() == 1 || k == K::L && b == B::Shr => return,
                _ => {}
            }
        }
        let used = (plan.temps + p.constants.len() as u8) + u8::from(p.reduce.is_some()) + temps;
        if used > 8 {
            return;
        }
        let mut skip = Vec::new();
        for (i, &base) in p.arrays.iter().enumerate() {
            let r = BASES[i];
            self.vector_input(base, r);
            if i != 0 && p.reduce.is_none() {
                // All loads precede the store in each block. Later blocks
                // see earlier stores. Only a positive destination distance
                // below a block width can introduce a loop-carried hazard.
                self.raw(&[
                    0x48,
                    0x89,
                    0xd0,
                    0x48,
                    0x29,
                    regs(r, 0),
                    0x48,
                    0xff,
                    0xc8,
                    0x48,
                    0x83,
                    0xf8,
                    31,
                    0x0f,
                    0x82,
                ]);
                skip.push(self.hole());
            }
        }
        self.vector_input(Local(p.index, p.counter), 0);
        self.vector_input(p.end, 1);
        if !p.counter.unsigned() {
            self.raw(&[0x48, 0x85, 0xc0, 0x0f, 0x88]);
            skip.push(self.hole());
        }
        self.raw(&[
            0x48,
            0x39,
            0xc8,
            0x0f,
            if p.counter.unsigned() { 0x83 } else { 0x8d },
        ]);
        skip.push(self.hole());
        self.raw(&[0x48, 0x29, 0xc1, 0x48, 0x83, 0xf9, p.lanes(), 0x0f, 0x82]);
        skip.push(self.hole());
        let mut wide_exit = None;
        if self.target != Target::RustLinux {
            self.raw(&[0x48, 0x83, 0xf9, 2 * p.lanes(), 0x0f, 0x82]);
            let small = self.hole();
            self.cpu_below(2);
            let baseline = self.hole();
            p.x86_body(self, &plan, true);
            self.raw(&[0xe9]);
            wide_exit = Some(self.hole());
            self.here(small);
            self.here(baseline);
        }
        p.x86_body(self, &plan, false);
        if let Some(at) = wide_exit {
            self.here(at);
        }
        self.vector_save(p.index, p.counter);
        if let Some((slot, op)) = p.reduce {
            let a = plan.temps + p.constants.len() as u8;
            // Fold high dwords/qwords into their partners. Operations
            // are associative modulo the original integer width.
            for shuffle in [0x4e, 0xb1]
                .into_iter()
                .take(if p.element.size() == 8 { 1 } else { 2 })
            {
                self.raw(&[0x66, 0x0f, 0x70, regs(0, a), shuffle]);
                p.x86_binary(self, op, a, a, 0, false);
            }
            self.raw(&[0x66, 0x48, 0x0f, 0x7e, regs(a, 0)]);
            self.vector_input(Local(slot, p.element), 1);
            self.width_prefix(p.element);
            self.raw(&[
                match op {
                    B::Add => 0x01,
                    B::Xor => 0x31,
                    B::Or => 0x09,
                    B::And => 0x21,
                    _ => unreachable!(),
                },
                0xc8,
            ]);
            self.vector_save(slot, p.element);
        }
        for at in skip {
            self.here(at);
        }
    }
}

impl Lanes {
    fn x86_body(&self, e: &mut Encoder, plan: &Plan, wide: bool) {
        let lanes = if wide { 2 } else { 1 } * self.lanes();
        e.raw(&[0x48, 0x83, 0xe1, lanes.wrapping_neg(), 0x48, 0x01, 0xc1]); // exclusive limit
        let size = self.element.size();
        for (i, &v) in self.constants.iter().enumerate() {
            let d = plan.temps + i as u8;
            e.vector_input(v, 0);
            if size == 8 {
                e.raw(&[0x66, 0x48, 0x0f, 0x6e, regs(d, 0)])
            } else {
                e.raw(&[0x66, 0x0f, 0x6e, regs(d, 0)])
            }
            if size == 1 {
                e.raw(&[0x66, 0x0f, 0x60, regs(d, d)]);
            }
            if size <= 2 {
                e.raw(&[0xf2, 0x0f, 0x70, regs(d, d), 0]);
            }
            e.raw(&[
                0x66,
                0x0f,
                0x70,
                regs(d, d),
                if size == 8 { 0x44 } else { 0 },
            ]);
        }
        if !self.constants.is_empty() {
            e.vector_input(Local(self.index, self.counter), 0);
            if wide {
                for i in 0..self.constants.len() {
                    let d = plan.temps + i as u8;
                    e.raw(&[
                        0xc4,
                        0xe2,
                        0x7d,
                        if size == 8 { 0x59 } else { 0x58 },
                        regs(d, d),
                    ]);
                }
            }
        }
        let a = plan.temps + self.constants.len() as u8;
        // Keep separate accumulators for independent AVX2 groups. The
        // complete read-compute-write sequence of a vector stays before
        // the next, so a block-width forward dependence remains valid.
        let limit = if self.reduce.is_some() { 8 - a } else { 4 };
        let unroll = if wide && plan.code.len() <= 12 && limit >= 2 {
            if limit >= 4 && lanes < 32 { 4 } else { 2 }
        } else {
            1
        };
        if let Some((_, op)) = self.reduce {
            for r in a..a + unroll {
                if wide {
                    e.raw(&[0xc5, 0xfd ^ (r << 3)])
                } else {
                    e.raw(&[0x66, 0x0f])
                }
                e.raw(&[if op == B::And { 0x76 } else { 0xef }, regs(r, r)]);
            }
        }
        let mut done = None;
        if unroll > 1 {
            let group = lanes * unroll;
            e.raw(&[0x48, 0x83, 0xe9, group, 0x0f, 0x82]); // RCX = last possible start
            let short = e.hole();
            e.raw(&[0x48, 0x39, 0xc8, 0x0f, 0x87]);
            let tail = e.hole();
            let start = e.bytes.len();
            for i in 0..unroll {
                self.x86_group(e, plan, true, a + i, i * 32);
            }
            e.raw(&[0x48, 0x83, 0xc0, group, 0x48, 0x39, 0xc8, 0x0f, 0x86]);
            let back = e.hole();
            e.patch(back, start);
            if let Some((_, op)) = self.reduce {
                let mut n = unroll;
                while n > 1 {
                    n /= 2;
                    for j in a..a + n {
                        self.x86_binary(e, op, j, j, j + n, true);
                    }
                }
            }
            e.here(short);
            e.here(tail);
            e.raw(&[0x48, 0x83, 0xc1, group, 0x48, 0x39, 0xc8, 0x0f, 0x84]);
            done = Some(e.hole());
        }
        let start = e.bytes.len();
        self.x86_group(e, plan, wide, a, 0);
        e.raw(&[0x48, 0x83, 0xc0, lanes, 0x48, 0x39, 0xc8, 0x0f, 0x85]);
        let back = e.hole();
        e.patch(back, start);
        if let Some(pos) = done {
            e.here(pos);
        }
        if wide {
            if self.reduce.is_some() {
                e.raw(&[0xc4, 0xe3, 0x7d, 0x39, regs(a, 0), 1]);
            }
            e.raw(&[0xc5, 0xf8, 0x77]);
            if let Some((_, op)) = self.reduce {
                self.x86_binary(e, op, a, a, 0, false);
            }
        }
    }

    fn x86_group(&self, e: &mut Encoder, plan: &Plan, wide: bool, a: u8, offset: u8) {
        let disp = if offset == 0 { 0 } else { 0x40 };
        let reg = |v: u8| match v {
            ACC => a,
            CONSTANT.. => plan.temps + (v - CONSTANT),
            _ => v,
        };
        for &(v, op) in &plan.code {
            let d = reg(v);
            match op {
                Term::Read(i) => {
                    if wide {
                        e.raw(&[0xc5, 0xfe])
                    } else {
                        e.raw(&[0xf3, 0x0f])
                    }
                    e.raw(&[
                        0x6f,
                        disp | 4 | d << 3,
                        (self.scale() as u8) << 6 | BASES[i as usize],
                    ]);
                    if offset != 0 {
                        e.raw(&[offset]);
                    }
                }
                Term::Binary(b, x, y) => self.x86_binary(e, b, d, reg(x), reg(y), wide),
                Term::Shift(b, k, n, x) => {
                    let r = reg(x);
                    if !wide && r != d {
                        e.raw(&[0x66, 0x0f, 0x6f, regs(d, r)]);
                    }
                    if wide {
                        e.raw(&[0xc5, 0xfd ^ (d << 3)])
                    } else {
                        e.raw(&[0x66, 0x0f])
                    }
                    let ext = if b == B::Shl {
                        6
                    } else if k.unsigned() {
                        2
                    } else {
                        4
                    };
                    e.raw(&[
                        0x70 + self.scale() as u8,
                        regs(ext, if wide { r } else { d }),
                        n,
                    ]);
                }
                _ => unreachable!(),
            }
        }
        if self.reduce.is_none() {
            if wide {
                e.raw(&[0xc5, 0xfe])
            } else {
                e.raw(&[0xf3, 0x0f])
            }
            e.raw(&[
                0x7f,
                disp | 4 | reg(plan.result) << 3,
                (self.scale() as u8) << 6 | BASES[0],
            ]);
            if offset != 0 {
                e.raw(&[offset]);
            }
        }
    }
    fn x86_binary(&self, e: &mut Encoder, b: B, d: u8, l: u8, r: u8, wide: bool) {
        if !wide && l != d {
            debug_assert_ne!(d, r);
            e.raw(&[0x66, 0x0f, 0x6f, regs(d, l)]);
        }
        if (self.element == K::U || self.element == K::I) && b == B::Mul {
            if wide {
                e.raw(&[0xc4, 0xe2, 0x7d ^ (l << 3), 0x40, regs(d, r)]);
            } else {
                // PMULUDQ multiplies the even dwords. Repeat on odd
                // lanes and interleave the two sets of low products.
                let t = 6;
                e.raw(&[
                    0x66,
                    0x0f,
                    0x70,
                    regs(t, d),
                    0xf5,
                    0x66,
                    0x0f,
                    0x70,
                    regs(t + 1, r),
                    0xf5,
                    0x66,
                    0x0f,
                    0xf4,
                    regs(d, r),
                    0x66,
                    0x0f,
                    0xf4,
                    regs(t, t + 1),
                    0x66,
                    0x0f,
                    0x70,
                    regs(d, d),
                    0x88,
                    0x66,
                    0x0f,
                    0x70,
                    regs(t, t),
                    0x88,
                    0x66,
                    0x0f,
                    0x62,
                    regs(d, t),
                ]);
            }
            return;
        }
        if wide {
            e.raw(&[
                0xc5,
                (if self.element == K::F { 0xfc } else { 0xfd }) ^ (l << 3),
            ])
        } else {
            if self.element != K::F {
                e.raw(&[0x66]);
            }
            e.raw(&[0x0f])
        }
        let op = if self.element.real() {
            match b {
                B::Add => 0x58,
                B::Sub => 0x5c,
                B::Mul => 0x59,
                B::Div => 0x5e,
                _ => unreachable!(),
            }
        } else {
            let scale = self.scale() as usize;
            match b {
                B::Add => [0xfc, 0xfd, 0xfe, 0xd4][scale],
                B::Sub => 0xf8 + scale as u8,
                B::Mul => 0xd5,
                B::And => 0xdb,
                B::Or => 0xeb,
                B::Xor => 0xef,
                _ => unreachable!(),
            }
        };
        e.raw(&[op, regs(d, r)]);
    }
}
