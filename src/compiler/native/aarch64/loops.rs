//! AArch64 lowering of the same counted loops recognized on x86-64.
//! The loop test is evaluated before accessing any array element.
use super::super::patterns::{Action, Address, ByteLoop, Counted, Limit, Scalar, VectorUpdate};
use super::*;
use crate::compiler::ir::Op;

impl Arm<'_> {
    pub(super) fn counted(&mut self, ops: &[Op]) -> Option<usize> {
        if let Some(b) = ByteLoop::parse(ops) {
            let len = b.len;
            self.indexed(b);
            return Some(len);
        }
        let c = Counted::parse(ops)?;
        if c.kind == K::U
            && let Some(v) = VectorUpdate::parse(c.code, c.index)
        {
            self.vectors(&c, v);
        } else {
            self.scalar_loop(&c)?;
        }
        Some(c.len)
    }

    // W4 is the current index, W5 the exclusive upper bound. Keep W4
    // unchanged when the test fails before the first iteration.
    fn test_range(&mut self, index: usize, bound: Limit) -> usize {
        self.mem(true, K::U, 4, 29, -(index as i64));
        match bound {
            Limit::Constant(n) => self.imm(5, n as i64),
            Limit::Local(n) => self.mem(true, K::U, 5, 29, -(n as i64)),
        }
        self.emit(0x6b05009f); // cmp w4,w5
        self.hole(0x54000002) // b.hs
    }
    fn indexed(&mut self, b: ByteLoop) {
        let done = self.test_range(b.index, b.bound);
        self.address(0, b.base, false);
        match b.action {
            Action::Fill(value) => self.imm(1, value as i64),
            Action::Count { slot, .. } => self.mem(true, K::U, 1, 29, -(slot as i64)),
        }
        if let Some(step) = b.stride {
            self.mem(true, K::U, 3, 29, -(step as i64));
            let mut completed = None;
            if matches!(b.action, Action::Fill(_)) && b.bound.possible(8) {
                // Test the last byte in a group in 64 bits. The limit
                // (bound - 7 * step) can be negative, even for a valid
                // unsigned step. All eight stores are in range if i < limit.
                self.code(&[0xcb030ca7, 0x8b0300e7, 0xeb07009f]);
                let few = self.hole(0x5400000a);
                for base in 8..=14 {
                    let prev = if base == 8 { 0 } else { base - 1 };
                    self.emit(0x8b030000 | prev << 5 | base);
                }
                let start = self.pos();
                self.emit(0x38246801);
                for base in 8..=14 {
                    self.emit(0x38246801 | base << 5);
                }
                self.code(&[0x0b030c84, 0xeb07009f]);
                self.back(0x5400000b, start);
                self.emit(0x6b05009f);
                completed = Some(self.hole(0x54000002));
                self.here(few);
            }
            let again = self.pos();
            match b.action {
                Action::Fill(_) => self.emit(0x38246801), // strb w1,[x0,x4]
                Action::Count { byte, invert, .. } => self.add_byte(0x38646806, byte, invert),
            }
            // Use a 32-bit add so wrapping indices follow unsigned C semantics.
            self.code(&[0x0b030084, 0x6b05009f]);
            self.back(0x54000003, again);
            if let Some(p) = completed {
                self.here(p)
            }
        } else {
            self.code(&[0x8b040000, 0x4b0400a2]); // first byte, remaining count
            match b.action {
                Action::Fill(_) => self.transfer(true, b.bound.possible(128)),
                Action::Count { byte, invert, .. } => self.count_byte(byte, invert),
            }
            self.mov(4, 5);
        }
        self.mem(false, K::U, 4, 29, -(b.index as i64));
        if let Action::Count { slot, .. } = b.action {
            self.mem(false, K::U, 1, 29, -(slot as i64));
        }
        self.here(done);
    }
    fn add_byte(&mut self, load: u32, byte: u8, invert: bool) {
        self.code(&[
            load,
            0x710000df | u32::from(byte) << 10,
            0x1a811421 ^ u32::from(invert) << 12,
        ]);
    }
    fn count_byte(&mut self, byte: u8, invert: bool) {
        self.emit(0x7101005f); // cmp w2,#64
        let small = self.hole(0x54000003);
        self.emit(0x4f000400); // movi v0.4s,#0
        if byte != 0 {
            self.imm(7, byte as i64);
            self.emit(0x4e010ce5); // dup v5.16b,w7
        }
        let start = self.pos();
        self.code(&[0xad400801, 0xad411003]); // load 64 bytes
        let compare = if byte == 0 { 0x4e209800 } else { 0x6e258c00 };
        for r in 1..=4 {
            self.emit(compare | r << 5 | r);
            if invert {
                self.emit(0x6e205800 | r << 5 | r);
            }
        }
        // Each match contributes -1. At most four are added in byte
        // lanes before two pairwise widenings to the 32-bit accumulator.
        self.code(&[0x4e228421, 0x4e248463, 0x4e238421, 0x4e202821, 0x4e606820]);
        self.add(0, 0, 64);
        self.code(&[0xd1010042, 0x7101005f]);
        self.back(0x54000002, start);
        self.code(&[0x4eb1b800, 0x1e260006, 0x4b060021]); // sum and subtract
        let done = self.hole(0x34000002);
        self.here(small);
        let start = self.pos();
        self.add_byte(0x38401406, byte, invert);
        self.emit(0x71000442);
        self.back(0x54000001, start);
        self.here(done);
    }
    fn row(&mut self, reg: u32, a: &Address<'_>) {
        self.address(reg, a.base, false);
        for term in a.terms.as_chunks::<3>().0 {
            let [Local(slot, _), Immediate(_, _, scale), _] = term else {
                unreachable!()
            };
            self.mem(true, K::U, 6, 29, -(*slot as i64));
            self.imm(7, *scale as i64);
            self.emit(0x9b0700c0 | reg << 10 | reg); // madd xD,x6,x7,xD
        }
    }
    // v0 holds the broadcast coefficient. Each lane processes one C
    // integer. MLA / MLS exploit the low-half product modulo 2^32.
    fn update_lanes(&mut self, op: B, lanes: u32) {
        for j in 0..lanes {
            let out = 1 + j;
            let src = 16 + j;
            let word = match op {
                B::Add => 0x4ea09400,
                B::Sub => 0x6ea09400,
                _ => {
                    self.emit(0x4ea09c00 | src << 5 | src);
                    let logic = match op {
                        B::Xor => 0x6e201c00,
                        B::Or => 0x4ea01c00,
                        B::And => 0x4e201c00,
                        _ => unreachable!(),
                    };
                    self.emit(logic | src << 16 | out << 5 | out);
                    continue;
                }
            };
            self.emit(word | src << 5 | out);
        }
    }
    fn vectors(&mut self, c: &Counted<'_>, v: VectorUpdate<'_>) {
        let done = self.test_range(c.index, Limit::Constant(c.bound as u32));
        self.row(0, &v.out);
        self.row(1, &v.src);
        self.code(&[0x8b040800, 0x8b040821, 0x4b0400a2]); // advance both rows past skipped elements
        match v.factor {
            Scalar::Literal(n) => self.imm(3, n as i64),
            Scalar::Local(n) => self.mem(true, K::U, 3, 29, -(n as i64)),
            Scalar::Element(a) => {
                self.row(3, &a);
                self.mem(true, K::U, 3, 3, 0);
            }
        }
        self.emit(0x4e040c60); // dup v0.4s,w3
        self.emit(0x7100405f);
        let few = self.hole(0x54000003);
        let block = self.pos();
        self.code(&[0xad400801, 0xad411003, 0xad404430, 0xad414c32]);
        self.update_lanes(v.op, 4);
        self.code(&[0xad000801, 0xad011003]);
        self.add(0, 0, 64);
        self.add(1, 1, 64);
        self.code(&[0x51004042, 0x7100405f]); // sub w2,w2,#16 + cmp
        self.back(0x54000002, block);
        self.here(few);
        self.emit(0x7100105f);
        let tail = self.hole(0x54000003);
        let block = self.pos();
        self.code(&[0x3dc00001, 0x3cc10430]);
        self.update_lanes(v.op, 1);
        self.code(&[0x3c810401, 0x51001042, 0x7100105f]);
        self.back(0x54000002, block);
        self.here(tail);
        let empty = self.hole(0x34000002);
        let start = self.pos();
        self.code(&[0xb8404426, 0xb9400007]);
        match v.op {
            B::Add => self.emit(0x1b031cc7),
            B::Sub => self.emit(0x1b039cc7),
            _ => {
                self.emit(0x1b037cc6);
                self.emit(match v.op {
                    B::Xor => 0x4a0600e7,
                    B::Or => 0x2a0600e7,
                    B::And => 0x0a0600e7,
                    _ => unreachable!(),
                });
            }
        }
        self.code(&[0xb8004407, 0x71000442]);
        self.back(0x54000001, start);
        self.here(empty);
        self.mem(false, K::U, 5, 29, -(c.index as i64));
        self.here(done);
    }
}
