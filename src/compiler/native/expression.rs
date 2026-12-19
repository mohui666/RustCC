//! Straight-line x86-64 evaluation. Only the private ABI's scratch
//! registers are live inside an expression. Delayed constants and frame
//! addresses have no side effects. Loads always retain their ordering.
use super::compact::{condition, target};
use super::*;
use crate::compiler::ir::Op;

pub(super) const REGS: [u8; 5] = [0, 1, 2, 6, 7];
#[derive(Clone, Copy)]
enum Value {
    Literal(i64),
    Frame(usize),
    Static(usize),
    Register,
    Saved(u8),
}
use Value::*;

#[derive(Clone, Copy)]
struct Operand {
    base: u8,
    scale: u8,
    index: Option<u8>,
    offset: i32,
}

impl Operand {
    fn reg(base: u8) -> Self {
        Self {
            base,
            scale: 0,
            index: None,
            offset: 0,
        }
    }
    fn rex(self) -> u8 {
        (self.base >> 3) | ((self.index.unwrap_or(0) >> 3) << 1)
    }
    fn load(self, e: &mut Encoder, k: K, r: u8) {
        e.load_ext(k, self.rex() | (r >> 3) << 2);
        self.encode(e, r & 7);
    }
    fn address(self, e: &mut Encoder, r: u8) {
        e.raw(&[0x48 | self.rex() | ((r >> 3) << 2), 0x8d]);
        self.encode(e, r & 7);
    }
    // A folded compare still reads exactly the original object. Only
    // narrow a promoted comparison when the literal fits and ordering
    // in the stored representation is equivalent.
    fn branch(
        self,
        e: &mut Encoder,
        k: K,
        ops: &[Op],
        branches: &mut Vec<(usize, usize)>,
    ) -> Option<usize> {
        if k.real() {
            return None;
        }
        let (n, label, cc, value, test) = match *ops {
            [Jz(label), ..] => (1, label, 0x84, 0, false),
            [Local(slot, rhs), Bin(b, t), ref rest @ ..]
                if !t.real()
                    && !rhs.real()
                    && k.size() == t.size()
                    && rhs.size() >= k.size()
                    && let Some(reg) = e.homes.get(slot) =>
            {
                let (n, label, cc) = target(rest, condition(b, t.unsigned())?)?;
                // cmp [address], home. The memory operand is the left side.
                e.memory_width(k, reg, self.rex());
                e.raw(&[if k.size() == 1 { 0x38 } else { 0x39 }]);
                self.encode(e, reg & 7);
                e.raw(&[0x0f, cc]);
                branches.push((e.hole(), label));
                return Some(n + 2);
            }
            [Kst(v), Bin(b, t), ref rest @ ..]
                if !t.real()
                    && k.size() <= t.size()
                    && (k == t || k.size() < t.size() || matches!(b, B::Eq | B::Ne))
                    && k.normalize(v) == v
                    && (k.size() != 8 || i32::try_from(v).is_ok()) =>
            {
                let unsigned = t.unsigned() || k.unsigned();
                let (n, label, cc) = target(rest, condition(b, unsigned)?)?;
                (n + 2, label, cc, v, false)
            }
            [Immediate(B::And, t, mask), ref rest @ ..]
                if !t.real()
                    && mask > 0
                    && t.normalize(i64::from(mask)) == i64::from(mask)
                    && k.normalize(i64::from(mask)) == i64::from(mask) =>
            {
                let (n, label, cc) = target(rest, 0x85)?;
                (n + 1, label, cc, i64::from(mask), true)
            }
            _ => return None,
        };
        let short = !test && k.size() != 1 && i8::try_from(value).is_ok();
        e.memory_width(k, 0, self.rex());
        let opcode = if test {
            if k.size() == 1 { 0xf6 } else { 0xf7 }
        } else if short {
            0x83
        } else if k.size() == 1 {
            0x80
        } else {
            0x81
        };
        e.raw(&[opcode]);
        self.encode(e, if test { 0 } else { 7 });
        let width = if short { 1 } else { k.size().min(4) };
        e.raw(&value.to_le_bytes()[..width]);
        e.raw(&[0x0f, cc]);
        branches.push((e.hole(), label));
        Some(n)
    }
    fn encode(self, e: &mut Encoder, d: u8) {
        let base = self.base & 7;
        let short = i8::try_from(self.offset).ok();
        let disp = if self.offset == 0 && base != 5 {
            0
        } else if short.is_some() {
            0x40
        } else {
            0x80
        };
        if self.index.is_some() || base == 4 {
            let index = self.index.unwrap_or(4) & 7;
            e.raw(&[disp | (d << 3) | 4, self.scale << 6 | index << 3 | base]);
        } else {
            e.raw(&[disp | (d << 3) | base]);
        }
        if disp == 0x40 {
            e.raw(&[self.offset as u8]);
        }
        if disp == 0x80 {
            e.int(self.offset);
        }
    }
}

fn alu(b: B) -> Option<u8> {
    match b {
        B::Add => Some(0),
        B::Or => Some(1),
        B::And => Some(4),
        B::Sub => Some(5),
        B::Xor => Some(6),
        b if b.comparison() => Some(7),
        _ => None,
    }
}
fn offset(op: Op) -> Option<i32> {
    match op {
        Offset(n) => i32::try_from(n).ok(),
        Immediate(B::Add, K::L | K::UL, x) => Some(x),
        Immediate(B::Sub, K::L | K::UL, x) => x.checked_neg(),
        _ => None,
    }
}

// Defer sign extension only when the next operation consumes the
// low word in this register group. In particular, a spilled left
// operand falls back to the full-width stack comparison.
fn low_word(ops: &[Op], slot: usize) -> bool {
    match ops {
        [Store(k), Pop, ..] | [Save(_, k) | StoreAt(k, _), ..] => k.size() <= 4,
        [Cast(K::I, k), ..] => !k.real() && k.size() < 4,
        [Immediate(_, K::I | K::U, _), ..] => true,
        [Bin(b, K::I | K::U), ..] if slot > 0 => *b == B::Mul || alu(*b).is_some(),
        [Local(..) | Kst(_), Bin(b, K::I | K::U), ..] if slot + 1 < REGS.len() => {
            *b == B::Mul || alu(*b).is_some()
        }
        _ => false,
    }
}
// A scaled bit-field extraction may need only one shift. Moving a
// power-of-two scale into a nonnegative mask is exact if the selected
// bits still fit both operations. Keep small scales available for SIB.
fn scaled_field(k: K, shift: i32, tail: &[Op]) -> Option<(i32, i32)> {
    let [
        Immediate(B::And, masked, mask),
        Immediate(b, result, n),
        ref rest @ ..,
    ] = *tail
    else {
        return None;
    };
    if !matches!(k, K::I | K::U | K::L | K::UL)
        || masked.real()
        || result.real()
        || masked.size() < 4
        || result.size() < 4
        || mask <= 0
        || !(0..(8 * k.size() as i32)).contains(&shift)
    {
        return None;
    }
    let scale = match b {
        B::Mul if n > 0 && n.count_ones() == 1 => n.trailing_zeros() as i32,
        B::Shl if (0..31).contains(&n) => n,
        _ => return None,
    };
    if scale <= 3 && matches!(rest.first(), Some(Bin(B::Add, K::UL))) {
        return None;
    }
    let mask = i32::try_from(i64::from(mask) << scale).ok()?;
    Some((shift - scale, mask))
}

fn shift_group(b: B, k: K) -> u8 {
    if b == B::Shl {
        0xe0
    } else if k.unsigned() {
        0xe8
    } else {
        0xf8
    }
}

impl Encoder {
    fn spill_arg(&mut self, v: Value, r: u8) -> bool {
        match v {
            Saved(s) => {
                self.raw(&[0x41, 0x50 + (s & 7)]);
                false
            }
            Literal(n) if i8::try_from(n).is_ok() => {
                self.raw(&[0x6a, n as u8]);
                false
            }
            Literal(n) if i32::try_from(n).is_ok() => {
                self.raw(&[0x68]);
                self.int(n as i32);
                false
            }
            _ => {
                self.materialize(v, r);
                self.raw(&[0x50 + r]);
                r == 0
            }
        }
    }

    // MUL and IMUL consume (E/R)AX and produce the high half in (E/R)DX.
    // Save only earlier materialized operands that actually own those
    // registers. The literal's evaluation slot can hold the dividend.
    fn reciprocal_division(&mut self, b: B, k: K, plan: division::Reciprocal, live: &[Value]) {
        let i = live.len() - 1;
        let r = REGS[i];
        let save_ax = i > 0 && matches!(live[0], Register);
        let save_dx = i > 2 && matches!(live[2], Register);
        if save_ax {
            self.raw(&[0x50]);
        }
        if save_dx {
            self.raw(&[0x52]);
        }
        let x = if matches!(r, 0 | 2) { REGS[i + 1] } else { r };
        let op = |e: &mut Self, ins: u8, d: u8, s: u8| {
            if !plan.word {
                e.raw(&[0x48]);
            }
            e.raw(&[ins, 0xc0 | s << 3 | d]);
        };
        if matches!(live[i], Register) && r != x {
            op(self, 0x89, x, r);
        } else {
            self.materialize(live[i], x);
        }
        self.materialize(Literal(plan.multiplier as i64), 0);
        if !plan.word {
            self.raw(&[0x48]);
        }
        self.raw(&[0xf7, if plan.signed { 0xe8 } else { 0xe0 } | x]);
        let correction = if b == B::Rem { 0 } else { x };
        if plan.adjust {
            if plan.signed {
                op(self, 0x01, 2, x);
            } else {
                if correction != x {
                    op(self, 0x89, correction, x);
                }
                op(self, 0x29, correction, 2);
                self.small_imm(correction, B::Shr, k, 1);
                op(self, 0x01, 2, correction);
            }
        }
        if plan.shift != 0 {
            self.small_imm(2, B::Shr, k, plan.shift.into());
        }
        if plan.signed {
            if correction != x {
                op(self, 0x89, correction, x);
            }
            self.small_imm(
                correction,
                B::Shr,
                if plan.word { K::U } else { K::UL },
                if plan.word { 31 } else { 63 },
            );
            op(self, 0x01, 2, correction);
        }
        let result = if b == B::Rem {
            if plan.word || plan.magnitude <= i32::MAX as u64 {
                self.small_imm(2, B::Mul, k, plan.magnitude as i32);
            } else {
                self.materialize(Literal(plan.magnitude as i64), 0);
                self.raw(&[0x48, 0x0f, 0xaf, 0xd0]);
            }
            op(self, 0x29, x, 2);
            x
        } else {
            if plan.negative {
                if !plan.word {
                    self.raw(&[0x48]);
                }
                self.raw(&[0xf7, 0xda]);
            }
            2
        };
        if r != result {
            op(self, 0x89, r, result);
        }
        if k == K::I {
            self.extend_reg(r, k);
        }
        if save_dx {
            self.raw(&[0x5a]);
        }
        if save_ax {
            self.raw(&[0x58]);
        }
    }
    fn power_division(&mut self, r: u8, t: u8, b: B, k: K, n: i64) {
        let w = k.size() as u8 * 8;
        let shift = n.trailing_zeros() as u8;
        if shift == 0 {
            if b == B::Rem {
                self.raw(&[0x31, 0xc0 | (r * 9)]);
            }
            return;
        }
        if !k.unsigned() {
            // Bias only negative dividends. Arithmetic right shift then
            // truncates toward zero, including the minimum signed value.
            self.width_prefix(k);
            self.raw(&[0x89, 0xc0 | (r << 3) | t]);
            if shift > 1 {
                self.small_imm(t, B::Shr, k, (w - 1) as i32);
            }
            self.small_imm(
                t,
                B::Shr,
                if w == 64 { K::UL } else { K::U },
                (w - shift) as i32,
            );
            self.width_prefix(k);
            self.raw(&[1, 0xc0 | (t << 3) | r]);
        }
        if b == B::Div {
            self.small_imm(r, B::Shr, k, shift as i32);
        } else {
            if shift <= 31 {
                self.small_imm(r, B::And, k, (n - 1) as i32);
            } else if shift == 32 {
                self.extend_reg(r, K::U);
            } else {
                // A 64-bit AND sign-extends its 32-bit immediate.
                // Extract a wider low field with two logical shifts.
                self.small_imm(r, B::Shl, K::UL, i32::from(64 - shift));
                self.small_imm(r, B::Shr, K::UL, i32::from(64 - shift));
            }
            if !k.unsigned() {
                self.width_prefix(k);
                self.raw(&[0x29, 0xc0 | (t << 3) | r]);
            }
        }
    }

    pub(super) fn load_ext(&mut self, k: K, flags: u8) {
        let i = self.bytes.len();
        let prefix = matches!(k, K::I8 | K::I16 | K::I | K::L | K::UL | K::D);
        if flags != 0 && !prefix {
            self.raw(&[0x40 | flags]);
        }
        self.load_opcode(k);
        if prefix {
            self.bytes[i] |= flags;
        }
    }
    fn memory_width(&mut self, k: K, r: u8, flags: u8) {
        if k.size() == 2 {
            self.raw(&[0x66]);
        }
        let rex = flags | (r >> 3) << 2 | if k.size() == 8 { 8 } else { 0 };
        if rex != 0 || k.size() == 1 && r >= 4 {
            self.raw(&[0x40 | rex]);
        }
    }
    fn source(&mut self, v: Value, d: u8) -> u8 {
        if let Saved(s) = v {
            return s;
        }
        self.materialize(v, d);
        d
    }
    fn rip_field(&mut self, n: usize, d: u8) {
        self.raw(&[5 | (d << 3)]);
        let at = self.hole();
        self.globals.push((at, n));
    }

    // A live borrowed value must be copied before its home is changed.
    fn protect_borrowed(&mut self, values: &mut [Value], reg: u8) {
        for (value, &dst) in values.iter_mut().zip(&REGS) {
            if matches!(*value,Saved(r) if r==reg) {
                self.materialize(*value, dst);
                *value = Register;
            }
        }
    }

    // Writing directly into the destination of the following assignment
    // is safe for matching representations. Retain any older value still
    // borrowed by the surrounding expression before changing its register.
    fn assignment(&mut self, live: &mut [Value], tail: &[Op], k: K) -> Option<u8> {
        let [Save(slot, t), ..] = *tail else {
            return None;
        };
        if !slots::same_scalar(k, t) {
            return None;
        }
        let reg = self.homes.get(slot)?;
        self.protect_borrowed(live, reg);
        Some(reg)
    }

    // A 32-bit signed expression may have deliberately omitted MOVSXD
    // when only a store followed. Do not reuse its high word as a value.
    fn reusable(k: K, producers: &[Op], tail: &[Op], d: usize) -> bool {
        k.size() == 8
            || producers
                .last()
                .is_some_and(|&op| stack::canonical(op, k) && (k != K::I || low_word(tail, d)))
    }

    pub(super) fn vector_input(&mut self, op: Op, r: u8) {
        match op {
            Local(s, k) => {
                if let Some(h) = self.homes.get(s) {
                    self.load_ext(k, 1);
                    self.raw(&[0xc0 | (r << 3) | (h & 7)]);
                } else {
                    self.load_opcode(k);
                    self.frame_operand(s, r);
                }
            }
            Addr(s) => self.materialize(Frame(s), r),
            Global(s) => self.materialize(Static(s), r),
            Kst(v) => self.materialize(Literal(v), r),
            _ => unreachable!(),
        }
    }
    fn materialize(&mut self, v: Value, r: u8) {
        match v {
            Register => {}
            Saved(s) => self.raw(&[0x4c, 0x89, 0xc0 | ((s & 7) << 3) | r]),
            Frame(slot) => {
                self.raw(&[0x48, 0x8d]);
                self.frame_operand(slot, r);
            }
            Static(n) => {
                self.raw(&[0x48, 0x8d]);
                self.rip_field(n, r);
            }
            Literal(0) => self.raw(&[0x31, 0xc0 | (r * 9)]),
            Literal(n) if u32::try_from(n).is_ok() => {
                self.raw(&[0xb8 + r]);
                self.int(n as i32);
            }
            Literal(n) if i32::try_from(n).is_ok() => {
                self.raw(&[0x48, 0xc7, 0xc0 | r]);
                self.int(n as i32);
            }
            Literal(n) => {
                self.raw(&[0x48, 0xb8 + r]);
                self.raw(&n.to_le_bytes());
            }
        }
    }

    fn extend_reg(&mut self, r: u8, k: K) {
        if k.size() == 8 {
            return;
        }
        if r == 0 {
            self.normalize(k);
            return;
        }
        if matches!(k, K::I8 | K::U8) && r >= 4 {
            self.raw(&[
                if k == K::I8 { 0x48 } else { 0x40 },
                0x0f,
                if k == K::I8 { 0xbe } else { 0xb6 },
            ]);
        } else if k == K::U {
            self.raw(&[0x89]);
        } else {
            self.load_opcode(k);
        }
        self.raw(&[0xc0 | (r * 9)]);
    }

    // DIV and IDIV have two implicit destinations. Only preserve live
    // expression operands which overlap RAX or RDX. The divisor must be
    // moved out of RDX before forming the high half of the dividend.
    fn variable_division(&mut self, b: B, k: K, values: &[Value], d: usize, tail: &[Op]) {
        let slot = d - 1;
        let dst = REGS[slot];
        let save_ax = slot > 0 && matches!(values[0], Register);
        let save_dx = slot > 2 && matches!(values[2], Register);
        if save_ax {
            self.raw(&[0x50]);
        }
        if save_dx {
            self.raw(&[0x52]);
        }
        self.place_value(values[slot], dst, 0);
        let divisor = match values[d] {
            Saved(r) => r,
            v => {
                let r = if REGS[d] == 2 { 1 } else { REGS[d] };
                self.place_value(v, REGS[d], r);
                r
            }
        };
        let wide = k.size() == 8;
        if k.unsigned() {
            self.raw(&[0x31, 0xd2]);
        } else {
            if wide {
                self.raw(&[0x48]);
            }
            self.raw(&[0x99]);
        }
        if wide || divisor >= 8 {
            self.raw(&[0x40 | (u8::from(wide) << 3) | (divisor >> 3)]);
        }
        self.raw(&[
            0xf7,
            (if k.unsigned() { 0xf0 } else { 0xf8 }) | (divisor & 7),
        ]);
        let src = if b == B::Div { 0 } else { 2 };
        if k == K::I && !low_word(tail, slot) {
            self.raw(&[0x48, 0x63, 0xc0 | (dst << 3) | src]);
        } else {
            self.place_value(Register, src, dst);
        }
        if save_dx {
            self.raw(&[0x5a]);
        }
        if save_ax {
            self.raw(&[0x58]);
        }
    }

    // Variable shifts use CL. Keep unrelated operands in their original
    // registers, including a prefix value which may already occupy RCX.
    fn variable_shift(&mut self, b: B, k: K, values: &[Value], d: usize) {
        let (lhs, rhs) = (REGS[d - 1], REGS[d]);
        let dst = if lhs == 1 { REGS[3] } else { lhs };
        self.place_value(values[d - 1], lhs, dst);
        let save = d > 2 && matches!(values[1], Register);
        let mut saved = rhs;
        if save && matches!(values[d], Register) && d + 1 == REGS.len() {
            // No spare register. Exchange the count with the live prefix.
            self.raw(&[0x48, 0x87, 0xc8 | rhs]);
        } else {
            if save {
                if matches!(values[d], Register) {
                    saved = REGS[d + 1];
                }
                self.place_value(Register, 1, saved);
            }
            self.place_value(values[d], rhs, 1);
        }
        if k.size() == 8 {
            self.raw(&[0x48]);
        }
        self.raw(&[0xd3, shift_group(b, k) | dst]);
        if save {
            self.place_value(Register, saved, 1);
        }
        self.place_value(Register, dst, lhs);
    }

    fn place_value(&mut self, value: Value, src: u8, dst: u8) {
        if matches!(value, Register) {
            if src != dst {
                self.raw(&[0x48, 0x89, 0xc0 | src << 3 | dst]);
            }
        } else {
            self.materialize(value, dst);
        }
    }

    fn small_imm(&mut self, r: u8, b: B, k: K, n: i32) {
        // Only comparisons may borrow the high register bank. TEST
        // addresses the register twice, CMP immediate only once.
        let flags = if b.comparison() && n == 0 {
            (r >> 3) * 5
        } else {
            r >> 3
        };
        self.memory_width(k, 0, flags);
        let reg = r & 7;
        let rr = 0xc0 | (reg * 9);
        match b {
            B::Mul if n > 0 && n.count_ones() == 1 => {
                self.raw(&[0xc1, 0xe0 | r, n.trailing_zeros() as u8])
            }
            B::Mul if i8::try_from(n).is_ok() => self.raw(&[0x6b, rr, n as u8]),
            B::Mul => {
                self.raw(&[0x69, rr]);
                self.int(n);
            }
            B::Shl | B::Shr => self.raw(&[0xc1, shift_group(b, k) | r, n as u8]),
            _ if b.comparison() && n == 0 => self.raw(&[0x85, rr]),
            _ => {
                let op = alu(b).unwrap() << 3;
                if let Ok(byte) = i8::try_from(n) {
                    self.raw(&[0x83, 0xc0 | op | reg, byte as u8]);
                } else {
                    if r == 0 {
                        self.raw(&[5 | op]);
                    } else {
                        self.raw(&[0x81, 0xc0 | op | reg]);
                    }
                    self.int(n);
                }
            }
        }
    }

    pub(super) fn reverse_bytes(&mut self, k: K, reg: u8) {
        match k {
            K::U16 => self.raw(&[0x66, 0xc1, 0xc0 | reg, 8]),
            K::U => self.raw(&[0x0f, 0xc8 | reg]),
            K::UL => self.raw(&[0x48, 0x0f, 0xc8 | reg]),
            _ => unreachable!(),
        }
    }
    pub(super) fn select_pair(&mut self, left: u8, right: u8, b: B, k: K) {
        let cc = condition(b, k.unsigned()).expect("integer comparison");
        let pair = 0xc0 | (left << 3) | right;
        self.raw(&[0x48, 0x3b, pair, 0x48, 0x0f, (cc ^ 0xc1), pair]);
    }
    fn reg_alu(&mut self, b: B, k: K, rex: u8) {
        self.memory_width(k, 0, rex);
        if b == B::Mul {
            self.raw(&[0x0f, 0xaf]);
        } else {
            self.raw(&[3 | (alu(b).unwrap() << 3)]);
        }
    }

    // Comparisons leave their operands intact, so a promoted left
    // operand can be referenced in place. Arithmetic needs a scratch
    // destination unless the caller explicitly proves a last use.
    fn alu_left(&mut self, b: B, v: Value, r: u8) -> u8 {
        if b.comparison() {
            self.source(v, r)
        } else {
            self.materialize(v, r);
            r
        }
    }

    fn finish_alu(
        &mut self,
        d: usize,
        b: B,
        k: K,
        rest: &[Op],
        branches: &mut Vec<(usize, usize)>,
    ) -> Option<usize> {
        let r = REGS[d];
        if let Some(cc) = condition(b, k.unsigned()) {
            if d == 0
                && let Some((n, label, jump)) = target(rest, cc)
            {
                self.raw(&[0x0f, jump]);
                branches.push((self.hole(), label));
                return Some(n);
            }
            if r >= 4 {
                self.raw(&[0x40]);
            }
            self.raw(&[0x0f, cc + 16, 0xc0 | r]);
            self.extend_reg(r, K::U8);
        } else if d == 0
            && matches!(b, B::Add | B::Sub | B::And | B::Or | B::Xor)
            && let Some((n, label, jump)) = target(rest, 0x85)
        {
            // These operations set ZF for the complete result width.
            // MUL and shifts (including a zero shift) need a fresh test.
            self.raw(&[0x0f, jump]);
            branches.push((self.hole(), label));
            return Some(n);
        } else if k == K::I && !low_word(rest, d) {
            self.extend_reg(r, K::I);
        }
        None
    }

    fn read_operand(&mut self, v: Value, r: u8, off: i32) -> Operand {
        if let Frame(n) = v {
            let mut mem = Operand::reg(5);
            mem.offset = self.displacement(n).wrapping_add(off);
            return mem;
        }
        let base = self.source(v, r);
        Operand {
            offset: off,
            ..Operand::reg(base)
        }
    }

    pub(super) fn fixed_move(&mut self, n: usize) {
        // An expression boundary may leave either pointer on the
        // evaluation stack. Retain the same overlap guarantee here.
        self.raw(&[0x5e, 0x5f, 0x57]);
        self.fixed_aggregate(n, Operand::reg(7), Some(Operand::reg(6)));
    }

    // Small aggregate assignments have an evaluated destination as their
    // result. Keep it in place, read the full source before storing and never
    // touch padding beyond the object. XMM0..5 are scratch on every target.
    fn fixed_aggregate(&mut self, n: usize, dst: Operand, src: Option<Operand>) {
        let width = (1usize << n.ilog2()).min(16);
        let count = n.div_ceil(width);
        let chunk = |e: &mut Self, mut mem: Operand, i: usize, load: bool| {
            mem.offset += (i * width).min(n - width) as i32;
            let (prefix, opcode) = match (width, load) {
                (16, true) => (0xf3, 0x6f),
                (16, false) => (0xf3, 0x7f),
                (8, true) => (0xf3, 0x7e),
                (8, false) => (0x66, 0xd6),
                (4, true) => (0x66, 0x6e),
                (4, false) => (0x66, 0x7e),
                _ => unreachable!(),
            };
            e.raw(&[prefix]);
            let rex = mem.rex();
            if rex != 0 {
                e.raw(&[0x40 | rex]);
            }
            e.raw(&[0x0f, opcode]);
            mem.encode(e, if src.is_some() { i as u8 } else { 0 });
        };
        if let Some(src) = src {
            for i in 0..count {
                chunk(self, src, i, true);
            }
        } else {
            self.raw(&[0x66, 0x0f, 0xef, 0xc0]);
        }
        for i in 0..count {
            chunk(self, dst, i, false);
        }
    }

    pub(super) fn store_displaced(&mut self, k: K, disp: i32) {
        self.raw(&[0x58, 0x59]);
        self.write_value(Register, 1, Register, 0, k, disp);
    }
    fn write_value(&mut self, addr: Value, a: u8, v: Value, r: u8, k: K, disp: i32) {
        let mem = if matches!(addr, Static(_)) && disp == 0 {
            None
        } else {
            Some(self.read_operand(addr, a, disp))
        };
        if let (Some(dest), Literal(n)) = (mem, v)
            && (k.size() != 8 || i32::try_from(n).is_ok())
        {
            self.memory_width(k, 0, dest.rex());
            self.raw(&[if k.size() == 1 { 0xc6 } else { 0xc7 }]);
            dest.encode(self, 0);
            self.raw(&n.to_le_bytes()[..k.size().min(4)]);
            return;
        }
        let r = self.source(v, r);
        self.memory_width(k, r, mem.map_or(0, Operand::rex));
        let r = r & 7;
        self.raw(&[if k.size() == 1 { 0x88 } else { 0x89 }]);
        if let Some(dest) = mem {
            dest.encode(self, r);
        } else if let Static(n) = addr {
            self.rip_field(n, r);
        }
    }

    fn modify_memory(&mut self, m: patterns::Modify, addr: Operand, spare: Option<u8>) {
        let group = alu(m.op).unwrap();
        let size = m.kind.size();
        match m.rhs {
            Kst(n) => {
                let short = i8::try_from(n).is_ok();
                self.memory_width(m.kind, 0, addr.rex());
                self.raw(&[if size == 1 {
                    0x80
                } else if short {
                    0x83
                } else {
                    0x81
                }]);
                addr.encode(self, group);
                let bytes = if short { 1 } else { size.min(4) };
                self.raw(&n.to_le_bytes()[..bytes]);
            }
            Local(s, k) => {
                let src = self.homes.get(s).unwrap_or_else(|| {
                    let reg = spare.unwrap();
                    self.load_opcode(k);
                    self.frame_operand(s, reg);
                    reg
                });
                self.memory_width(m.kind, src, addr.rex());
                self.raw(&[group << 3 | u8::from(size != 1)]);
                addr.encode(self, src & 7);
            }
            _ => unreachable!(),
        }
    }
    // Consume a straight-line prefix. Non-scalar instructions, calls and
    // control-flow joins continue to use the private stack convention.
    pub(super) fn expression(
        &mut self,
        ops: &[Op],
        start_pc: usize,
        cached: bool,
        tail_calls: bool,
        branches: &mut Vec<(usize, usize)>,
    ) -> Option<(usize, bool)> {
        let mut live = [Register; REGS.len()];
        let mut depth = usize::from(cached);
        if cached {
            let pushed = self.bytes.pop();
            debug_assert_eq!(pushed, Some(0x50));
        }
        let mut i = 0;
        while let Some(&op) = ops.get(i) {
            let d = depth.saturating_sub(1);
            let top = REGS[d];
            let tail = &ops[i + 1..];
            if depth != 0
                && matches!(op, Dup | Offset(_) | Immediate(B::Add, ..))
                && let Some(m) = patterns::Modify::parse(&ops[i..])
                && (depth < REGS.len()
                    || !matches!(m.rhs,Local(s,_) if self.homes.get(s).is_none()))
            {
                let addr = self.read_operand(live[d], top, m.disp);
                i += m.len;
                self.modify_memory(m, addr, REGS.get(depth).copied());
                depth -= 1;
                continue;
            }
            // Fold a right-hand load into the arithmetic instruction.
            // For a pointer dereference, require the original width even
            // when just the low word of the result would be sufficient.
            if depth >= 2 && !matches!(live[d], Static(_)) {
                let displacement = offset(op);
                let skip = usize::from(displacement.is_some());
                if let [Load(kind), Bin(b, k), rest @ ..] = &ops[i + skip..]
                    && !kind.real()
                    && !k.real()
                    && kind.size() == k.size()
                    && k.size() >= 4
                    && (alu(*b).is_some() || *b == B::Mul)
                {
                    let mem = self.read_operand(live[d], top, displacement.unwrap_or(0));
                    let left = self.alu_left(*b, live[d - 1], REGS[d - 1]);
                    self.reg_alu(*b, *k, mem.rex() | (left >> 3) << 2);
                    mem.encode(self, left & 7);
                    i += skip + 2;
                    if let Some(n) = self.finish_alu(d - 1, *b, *k, rest, branches) {
                        return Some((i + n, false));
                    }
                    live[d - 1] = Register;
                    depth -= 1;
                    continue;
                }
            }
            match op {
                Addr(slot) if self.homes.get(slot).is_some() => break,
                Kst(_) | Local(_, _) | Addr(_) | Global(_) | Func(_) if depth < REGS.len() => {
                    let r = REGS[depth];
                    if let Local(slot, kind) = op
                        && depth != 0
                        && let [Bin(b, k), rest @ ..] = tail
                        && !k.real()
                        && !kind.real()
                        && k.size() >= 4
                        && kind.size() >= k.size()
                        && (alu(*b).is_some() || *b == B::Mul)
                    {
                        let lhs = self.alu_left(*b, live[d], top);
                        let high = (lhs >> 3) << 2;
                        if let Some(s) = self.homes.get(slot) {
                            self.reg_alu(*b, *k, high | s >> 3);
                            self.raw(&[0xc0 | (lhs & 7) << 3 | (s & 7)]);
                        } else {
                            self.reg_alu(*b, *k, high);
                            self.frame_operand(slot, lhs & 7);
                        }
                        if let Some(n) = self.finish_alu(d, *b, *k, rest, branches) {
                            return Some((i + 2 + n, false));
                        }
                        live[d] = Register;
                        i += 2;
                        continue;
                    }
                    live[depth] = match op {
                        Kst(x) => Literal(x),
                        Addr(n) => Frame(n),
                        Global(n) => Static(n),
                        Func(id) => {
                            self.raw(&[0x48, 0x8d, 5 | (r << 3)]);
                            let at = self.hole();
                            self.functions.push((at, id));
                            Register
                        }
                        Local(slot, _) if let Some(s) = self.homes.get(slot) => Saved(s),
                        Local(slot, k) => {
                            if depth == 0 {
                                let mem = self.read_operand(Frame(slot), r, 0);
                                if let Some(n) = mem.branch(self, k, tail, branches) {
                                    return Some((i + 1 + n, false));
                                }
                            }
                            if let Some(dst) = self.assignment(&mut live[..depth], tail, k) {
                                self.load_ext(k, 4);
                                self.frame_operand(slot, dst & 7);
                                i += 2;
                                continue;
                            }
                            self.load_opcode(if k == K::I && low_word(tail, depth) {
                                K::U
                            } else {
                                k
                            });
                            self.frame_operand(slot, r);
                            Register
                        }
                        _ => unreachable!(),
                    };
                    depth += 1;
                }
                Dup if depth > 0 && depth < REGS.len() => {
                    if matches!(live[d], Register) {
                        self.raw(&[0x48, 0x89, 0xc0 | (top << 3) | REGS[depth]]);
                    }
                    live[depth] = live[d];
                    depth += 1;
                }
                Pop if depth != 0 => depth -= 1,
                StoreAt(k, disp) if depth >= 2 => {
                    self.write_value(live[d - 1], REGS[d - 1], live[d], top, k, disp);
                    depth -= 2;
                }
                WriteBytes(k, big) if depth >= 2 => {
                    self.materialize(live[d], top);
                    if big {
                        self.reverse_bytes(k, top);
                    }
                    self.write_value(live[d - 1], REGS[d - 1], Register, top, k, 0);
                    depth -= 2;
                }
                Store(k) if depth >= 2 => {
                    let a = REGS[d - 1];
                    self.write_value(live[d - 1], a, live[d], top, k, 0);
                    if matches!(tail.first(), Some(Pop)) {
                        i += 1;
                        depth -= 2;
                    } else {
                        if matches!(live[d], Register) {
                            self.raw(&[0x48, 0x89, 0xc0 | (top << 3) | a]);
                        }
                        live[d - 1] = live[d];
                        depth -= 1;
                    }
                }
                Load(k) | ReadBytes(k, _) if depth != 0 => {
                    if !matches!(op, ReadBytes(_, true))
                        && let Some(dst) = self.assignment(&mut live[..d], tail, k)
                    {
                        if let Static(base) = live[d] {
                            self.load_ext(k, 4);
                            self.rip_field(base, dst & 7);
                        } else {
                            self.read_operand(live[d], top, 0).load(self, k, dst);
                        }
                        depth -= 1;
                        i += 2;
                        continue;
                    }
                    if let Static(base) = live[d] {
                        self.load_opcode(k);
                        self.rip_field(base, top);
                    } else {
                        let mem = self.read_operand(live[d], top, 0);
                        if depth == 1
                            && matches!(op, Load(_))
                            && let Some(n) = mem.branch(self, k, tail, branches)
                        {
                            return Some((i + 1 + n, false));
                        }
                        mem.load(self, k, top);
                    }
                    if matches!(op, ReadBytes(_, true)) {
                        self.reverse_bytes(k, top);
                    }
                    live[d] = Register;
                }
                Cast(a, b) if depth != 0 && !a.real() && !b.real() => {
                    if !Self::trivial_cast(a, b) {
                        if let Literal(n) = live[d] {
                            live[d] = Literal(b.normalize(n));
                        } else {
                            self.materialize(live[d], top);
                            self.extend_reg(top, b);
                            live[d] = Register;
                        }
                    }
                }
                Immediate(B::Mul, K::L | K::UL, 1 | 2 | 4 | 8) | Bin(B::Add, K::UL)
                    if depth >= 2
                        && (matches!(op, Bin(..))
                            || matches!(tail.first(), Some(Bin(B::Add, K::UL)))) =>
                {
                    let (skip, scale) = match op {
                        Immediate(_, _, x) => (1, x.trailing_zeros() as u8),
                        _ => (0, 0),
                    };
                    let rest = &tail[skip..];
                    let disp = rest.first().and_then(|&op| offset(op));
                    let advance = usize::from(disp.is_some());
                    let r = REGS[d - 1];
                    let mut mem = self.read_operand(live[d - 1], r, disp.unwrap_or(0));
                    mem.index = Some(self.source(live[d], top));
                    mem.scale = scale;
                    i += skip + advance;
                    if let Some(&load @ (Load(k) | ReadBytes(k, _))) = rest.get(advance) {
                        if depth == 2
                            && matches!(load, Load(_))
                            && let Some(n) = mem.branch(self, k, &rest[advance + 1..], branches)
                        {
                            return Some((i + 2 + n, false));
                        }
                        if !matches!(load, ReadBytes(_, true))
                            && let Some(dst) =
                                self.assignment(&mut live[..d - 1], &rest[advance + 1..], k)
                        {
                            mem.load(self, k, dst);
                            depth -= 2;
                            i += 3;
                            continue;
                        }
                        mem.load(self, k, r);
                        if matches!(load, ReadBytes(_, true)) {
                            self.reverse_bytes(k, r);
                        }
                        i += 1;
                    } else if let Some(dst) =
                        self.assignment(&mut live[..d - 1], &rest[advance..], K::UL)
                    {
                        mem.address(self, dst);
                        depth -= 2;
                        i += 2;
                        continue;
                    } else {
                        mem.address(self, r);
                    }
                    live[d - 1] = Register;
                    depth -= 1;
                }
                op if depth != 0
                    && offset(op).is_some()
                    && matches!(tail.first(), Some(Load(_) | ReadBytes(..))) =>
                {
                    let mem = self.read_operand(live[d], top, offset(op).unwrap());
                    if let Load(k) | ReadBytes(k, _) = tail[0] {
                        if depth == 1
                            && matches!(tail[0], Load(_))
                            && let Some(n) = mem.branch(self, k, &tail[1..], branches)
                        {
                            return Some((i + 2 + n, false));
                        }
                        if !matches!(tail[0], ReadBytes(_, true))
                            && let Some(dst) = self.assignment(&mut live[..d], &tail[1..], k)
                        {
                            mem.load(self, k, dst);
                            depth -= 1;
                            i += 3;
                            continue;
                        }
                        mem.load(self, k, top);
                        if matches!(tail[0], ReadBytes(_, true)) {
                            self.reverse_bytes(k, top);
                        }
                    }
                    live[d] = Register;
                    i += 1;
                }
                op if depth > 0
                    && let Some(n) = offset(op)
                    && matches!(live[d], Saved(_) | Frame(_)) =>
                {
                    let mem = self.read_operand(live[d], top, n);
                    if let Some(dst) = self.assignment(&mut live[..d], tail, K::UL) {
                        mem.address(self, dst);
                        depth -= 1;
                        i += 2;
                        continue;
                    }
                    mem.address(self, top);
                    live[d] = Register;
                }
                Offset(n) if depth != 0 && i32::try_from(n).is_ok() => {
                    self.materialize(live[d], top);
                    self.small_imm(top, B::Add, K::UL, n as i32);
                    live[d] = Register;
                }
                Immediate(B::And, k @ (K::I | K::U | K::L | K::UL), mask)
                    if depth == 1
                        && let Some((n, label, cc)) = target(tail, 0x85) =>
                {
                    let r = self.source(live[0], 0);
                    let byte = u8::try_from(mask).is_ok();
                    let rex = (r >> 3) | if k.size() == 8 && mask < 0 { 8 } else { 0 };
                    if rex != 0 || byte && r >= 4 {
                        self.raw(&[0x40 | rex]);
                    }
                    self.raw(&[if byte { 0xf6 } else { 0xf7 }, 0xc0 | (r & 7)]);
                    self.raw(&mask.to_le_bytes()[..if byte { 1 } else { 4 }]);
                    self.raw(&[0x0f, cc]);
                    branches.push((self.hole(), label));
                    return Some((i + 1 + n, false));
                }
                Immediate(B::Shr, k, n)
                    if depth > 0
                        && let Some((delta, mask)) = scaled_field(k, n, tail) =>
                {
                    self.materialize(live[d], top);
                    if delta > 0 {
                        self.small_imm(top, B::Shr, k, delta);
                    }
                    if delta < 0 {
                        self.small_imm(top, B::Shl, K::U, -delta);
                    }
                    self.small_imm(top, B::And, K::U, mask);
                    live[d] = Register;
                    i += 3;
                    continue;
                }
                Immediate(b, k, n)
                    if depth != 0
                        && !k.real()
                        && k.size() >= 4
                        && (matches!(b, B::Mul | B::Shl | B::Shr) || alu(b).is_some()) =>
                {
                    if let Saved(src) = live[d]
                        && b == B::Mul
                    {
                        self.raw(&[if k.size() == 8 { 0x49 } else { 0x41 }]);
                        let pair = 0xc0 | top << 3 | (src & 7);
                        if let Ok(n) = i8::try_from(n) {
                            self.raw(&[0x6b, pair, n as u8]);
                        } else {
                            self.raw(&[0x69, pair]);
                            self.int(n);
                        }
                    } else {
                        self.materialize(live[d], top);
                        self.small_imm(top, b, k, n);
                    }
                    if !(b == B::And && n >= 0)
                        && let Some(n) = self.finish_alu(d, b, k, tail, branches)
                    {
                        return Some((i + 1 + n, false));
                    }
                    live[d] = Register;
                }
                Bin(b @ (B::Shl | B::Shr), k @ (K::I | K::L | K::U | K::UL)) if depth >= 2 => {
                    if let Literal(n) = live[d] {
                        let r = REGS[d - 1];
                        self.materialize(live[d - 1], r);
                        self.small_imm(r, b, k, n as i32);
                    } else {
                        self.variable_shift(b, k, &live, d);
                    }
                    if k == K::I && !low_word(tail, d - 1) {
                        self.extend_reg(REGS[d - 1], k);
                    }
                    live[d - 1] = Register;
                    depth -= 1;
                }
                Bin(b, k)
                    if depth >= 2
                        && !k.real()
                        && k.size() >= 4
                        && (b == B::Mul || alu(b).is_some()) =>
                {
                    let r = REGS[d - 1];
                    if let Literal(n) = live[d]
                        && (k.size() == 4 || i32::try_from(n).is_ok())
                    {
                        let lhs = self.alu_left(b, live[d - 1], r);
                        self.small_imm(lhs, b, k, n as i32);
                    } else {
                        let lhs = self.alu_left(b, live[d - 1], r);
                        let rhs = self.source(live[d], top);
                        self.reg_alu(b, k, (lhs >> 3) << 2 | rhs >> 3);
                        self.raw(&[0xc0 | ((lhs & 7) << 3) | (rhs & 7)]);
                    }
                    if let Some(n) = self.finish_alu(d - 1, b, k, tail, branches) {
                        return Some((i + 1 + n, false));
                    }
                    live[d - 1] = Register;
                    depth -= 1;
                }
                Select(b, k) if depth >= 2 => {
                    let r = REGS[d - 1];
                    self.materialize(live[d - 1], r);
                    self.materialize(live[d], top);
                    self.select_pair(r, top, b, k);
                    live[d - 1] = Register;
                    depth -= 1;
                }
                Save(slot, k) if depth > 0 => {
                    if let Some(reg) = self.homes.get(slot) {
                        self.protect_borrowed(&mut live[..d], reg);
                        let src = self.source(live[d], top);
                        if src != reg {
                            self.load_ext(k, 4 | (src >> 3));
                            self.raw(&[0xc0 | ((reg & 7) << 3) | (src & 7)]);
                        }
                        if tail.first() == Some(&Local(slot, k))
                            && Self::reusable(k, &ops[..i], &tail[1..], d)
                        {
                            i += 2;
                            continue;
                        }
                    } else {
                        self.write_value(Frame(slot), 0, live[d], top, k, 0);
                        if tail.first() == Some(&Local(slot, k)) {
                            if !Self::reusable(k, &ops[..i], &tail[1..], d) {
                                self.materialize(live[d], top);
                                self.extend_reg(top, k);
                                live[d] = Register;
                            }
                            i += 2;
                            continue;
                        }
                    }
                    depth -= 1;
                }
                Copy(n @ 4..=96) if depth >= 2 => {
                    let src = self.read_operand(live[d], top, 0);
                    let dst = self.read_operand(live[d - 1], REGS[d - 1], 0);
                    self.fixed_aggregate(n, dst, Some(src));
                    depth -= 1;
                }
                Clear(n @ 4..=96) if depth >= 1 => {
                    let dst = self.read_operand(live[d], top, 0);
                    self.fixed_aggregate(n, dst, None);
                    depth -= 1;
                }
                Update(slot, k @ (K::UL | K::L), delta)
                    if depth != 0
                        && let Saved(base) = live[d]
                        && self.homes.get(slot) == Some(base)
                        && let [Load(t), ..] = *tail =>
                {
                    // Dereference the old pointer in place. It has no
                    // escaping address and neither access is volatile.
                    self.protect_borrowed(&mut live[..d], base);
                    Operand::reg(base).load(self, t, top);
                    self.update_home(base, k, delta);
                    live[d] = Register;
                    i += 2;
                    continue;
                }
                Update(slot, k, delta) => {
                    if let Some(reg) = self.homes.get(slot) {
                        self.protect_borrowed(&mut live[..depth], reg);
                    }
                    self.update(slot, k, delta);
                    // ADD, INC and DEC set ZF in the updated width. A
                    // following sign extension preserves the flags.
                    if depth == 0
                        && matches!(k, K::I | K::U | K::L | K::UL)
                        && let [
                            Local(s, t),
                            Kst(0),
                            Bin(c @ (B::Eq | B::Ne), u),
                            Jz(label),
                            ..,
                        ] = *tail
                        && slot == s
                        && k == t
                        && k == u
                    {
                        self.raw(&[0x0f, if c == B::Eq { 0x85 } else { 0x84 }]);
                        branches.push((self.hole(), label));
                        return Some((i + 5, false));
                    }
                }
                Direct(_, n, _) | Call(n, ..) if n > 0 || depth < REGS.len() => {
                    let target = match op {
                        Direct(id, ..) => Some(id),
                        Call(_, _, true) if self.indirect_registers(n) => None,
                        _ => break,
                    };
                    let start = depth.saturating_sub(n as usize);
                    let prefix = start.saturating_sub(usize::from(target.is_none()));
                    let reg_call = target.is_none_or(|id| self.uses_registers(id));
                    for j in 0..prefix {
                        // An earlier operand may still borrow a caller-saved
                        // register, even after the local itself becomes dead.
                        if matches!(live[j], Register | Saved(8..=11)) {
                            self.spill_arg(live[j], REGS[j]);
                            live[j] = Register;
                        }
                    }
                    // A materialized function pointer may occupy the
                    // first argument register. Save it before sliding
                    // arguments down. A borrowed home can be called as-is.
                    let mut callee = None;
                    if target.is_none() && start != 0 {
                        if let Saved(r) = live[prefix] {
                            callee = Some(r);
                        } else {
                            self.spill_arg(live[prefix], REGS[prefix]);
                        }
                    }
                    if reg_call {
                        let missing = (n as usize).saturating_sub(depth);
                        for j in 0..depth - start {
                            let i = if missing == 0 { j } else { depth - 1 - j };
                            let reg = REGS[missing + i];
                            let src = REGS[start + i];
                            let v = live[start + i];
                            self.place_value(v, src, reg);
                        }
                        for i in (0..missing).rev() {
                            self.raw(&[0x58 + REGS[i]]);
                        }
                    } else {
                        for j in prefix..depth {
                            self.spill_arg(live[j], REGS[j]);
                        }
                    }
                    if let Some(id) = target
                        && tail_calls
                        && prefix == 0
                        && tail.first() == Some(&Ret)
                        && self.calls.get(id) == Some(&CallKind::Chain)
                    {
                        self.restore_frame();
                        self.raw(&[0xe9]);
                        let at = self.hole();
                        self.functions.push((at, id));
                        return Some((i + 2, false));
                    }
                    self.protect_call(start_pc + i, false);
                    if let Some(id) = target {
                        self.direct(id, n as usize);
                    } else {
                        // R11 is free after argument placement and spill protection.
                        let r = callee.unwrap_or_else(|| {
                            self.raw(&[0x41, 0x5b]);
                            11
                        });
                        self.raw(&[0x41, 0xff, 0xd0 | (r & 7)]);
                    }
                    self.protect_call(start_pc + i, true);
                    if !reg_call {
                        self.pop_args(n);
                    }
                    if prefix > 0 {
                        self.raw(&[0x48, 0x89, 0xc0 | REGS[prefix]]);
                    }
                    for j in (0..prefix).rev() {
                        if matches!(live[j], Register) {
                            self.raw(&[0x58 + REGS[j]]);
                        }
                    }
                    live[prefix] = Register;
                    depth = prefix + 1;
                }
                Bin(b @ (B::Div | B::Rem), k)
                    if depth >= 2
                        && !k.real()
                        && k.size() >= 4
                        && let Literal(n) = live[d]
                        && (k.unsigned() || n > 0)
                        && (n as u64).is_power_of_two()
                        && k.normalize(n) == n =>
                {
                    let r = REGS[d - 1];
                    self.materialize(live[d - 1], r);
                    self.power_division(r, top, b, k, n);
                    if k == K::I {
                        self.extend_reg(r, k);
                    }
                    live[d - 1] = Register;
                    depth -= 1;
                }
                Bin(b @ (B::Div | B::Rem), k)
                    if depth >= 2
                        && let Literal(n) = live[d]
                        && let Some(plan) = division::Reciprocal::new(k, n) =>
                {
                    self.reciprocal_division(b, k, plan, &live[..d]);
                    live[d - 1] = Register;
                    depth -= 1;
                }
                Bin(b @ (B::Div | B::Rem), k @ (K::I | K::U | K::L | K::UL)) if depth >= 2 => {
                    self.variable_division(b, k, &live, d, tail);
                    live[d - 1] = Register;
                    depth -= 1;
                }
                Jz(label) if depth == 1 => {
                    let r = self.source(live[0], 0);
                    self.raw(&[
                        if r >= 8 { 0x4d } else { 0x48 },
                        0x85,
                        0xc0 | ((r & 7) * 9),
                        0x0f,
                        0x84,
                    ]);
                    branches.push((self.hole(), label));
                    return Some((i + 1, false));
                }
                Ret if depth == 1 => {
                    self.materialize(live[0], 0);
                    self.xreturn();
                    return Some((i + 1, false));
                }
                _ => break,
            }
            i += 1;
        }
        let mut in_rax = false;
        for (j, &v) in live[..depth].iter().enumerate() {
            in_rax = self.spill_arg(v, REGS[j]);
        }
        (i != 0).then_some((i, in_rax))
    }
}
