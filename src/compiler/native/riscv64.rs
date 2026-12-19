//! RV64IMAFD (Linux). x18 holds the thread token, x19..21 the process
//! arguments. x22..31 cache expression values between control-flow edges.
//! All calls preserve 16-byte alignment. x3 (gp) and x4 (tp) stay untouched.
use super::super::ir::Op;
use super::stack::Machine;
use super::*;
mod memory;
mod system;

const RA: u32 = 1;
const SP: u32 = 2;
const FP: u32 = 8;
const ARGS: u32 = 9;
const A0: u32 = 10;
const A1: u32 = 11;
const A2: u32 = 12;
const A3: u32 = 13;
const A4: u32 = 14;
const A5: u32 = 15;
const A6: u32 = 16;
const A7: u32 = 17;
const TOKEN: u32 = 18;
const EQ: u32 = 0;
const NE: u32 = 1;
const LT: u32 = 4;
const GE: u32 = 5;
const LTU: u32 = 6;
const GEU: u32 = 7;
struct Rv<'a>(&'a mut Encoder);

fn split(n: i64) -> (i64, i64) {
    let lo = n << 52 >> 52;
    (n.wrapping_sub(lo), lo)
}
fn rel_pair(reg: u32, link: Option<u32>) -> (u32, u32) {
    (
        0x17 | reg << 7,
        reg << 15
            | match link {
                Some(d) => 0x67 | d << 7,
                None => 0x13 | reg << 7,
            },
    )
}
fn words(b: &[u8], at: usize) -> Result<(u32, u32)> {
    let bytes = b
        .get(at..)
        .and_then(|b| b.get(..8))
        .ok_or_else(|| error(0, "missing RISC-V relocation pair"))?;
    let word = |i: usize| u32::from_le_bytes([bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]);
    Ok((word(0), word(4)))
}
#[cfg(not(target_os = "none"))]
pub(super) fn call(b: &[u8], at: usize) -> bool {
    b[at..at + 4] == 0x97u32.to_le_bytes()
}
#[cfg(not(target_os = "none"))]
pub(super) fn pair(b: &[u8], at: usize) -> Result<u32> {
    let pair = words(b, at)?;
    let r = (pair.0 >> 7) & 31;
    if r == 0 || pair != rel_pair(r, (r == RA).then_some(RA)) {
        return Err(error(0, "invalid RISC-V relocation pair"));
    }
    Ok(r)
}
pub(super) fn patch(b: &mut [u8], at: usize, dest: usize) -> Result<()> {
    let (hi, lo) = split(dest as i64 - at as i64);
    let (a, c) = words(b, at)?;
    if i32::try_from(hi).is_err() || a & 0x7f != 0x17 || !matches!(c & 0x7f, 0x13 | 0x67) {
        return Err(error(0, "invalid or out-of-range RISC-V relocation"));
    }
    b[at..at + 4].copy_from_slice(&(a | hi as u32).to_le_bytes());
    b[at + 4..at + 8].copy_from_slice(&(c | (lo as u32) << 20).to_le_bytes());
    Ok(())
}

fn r(op: u32, d: u32, x: u32, y: u32) -> u32 {
    op | d << 7 | x << 15 | y << 20
}
fn i(op: u32, d: u32, x: u32, n: i64) -> u32 {
    r(op, d, x, n as u32)
}
fn br(f: u32, x: u32, y: u32, n: i64) -> u32 {
    assert!((-4096..4096).contains(&n) && n % 2 == 0);
    let n = n as u32;
    r(0x63 | f << 12, 0, x, y)
        | (n & 0x1000) << 19
        | (n & 0x7e0) << 20
        | (n & 0x1e) << 7
        | (n & 0x800) >> 4
}
fn signed12(n: i64) -> bool {
    (-2048..2048).contains(&n)
}

impl Rv<'_> {
    fn emit(&mut self, word: u32) {
        self.0.raw(&word.to_le_bytes())
    }
    fn pair(&mut self, reg: u32, link: Option<u32>) -> usize {
        let at = self.pos();
        let (a, b) = rel_pair(reg, link);
        self.emit(a);
        self.emit(b);
        at
    }
    fn forward(&mut self, f: u32, x: u32, y: u32) -> usize {
        let at = self.pos();
        self.emit(br(f, x, y, 0));
        at
    }
    fn here(&mut self, at: usize) {
        let n = self.pos() - at;
        let out = &mut self.0.bytes[at..at + 4];
        let code = u32::from_le_bytes((&*out).try_into().unwrap()) | br(EQ, 0, 0, n as i64);
        out.copy_from_slice(&code.to_le_bytes());
    }
    fn back(&mut self, f: u32, x: u32, y: u32, to: usize) {
        self.emit(br(f, x, y, to as i64 - self.pos() as i64));
    }
    fn shl(&mut self, d: u32, x: u32, n: i64) {
        self.emit(i(0x1013, d, x, n));
    }
    fn shr(&mut self, d: u32, x: u32, n: i64) {
        self.emit(i(0x5013, d, x, n));
    }
    fn sum(&mut self, d: u32, x: u32, y: u32) {
        self.emit(r(0x33, d, x, y));
    }
    fn diff(&mut self, d: u32, x: u32, y: u32) {
        self.emit(r(0x40000033, d, x, y));
    }
    fn fp_in(&mut self, k: K, d: u32, x: u32) {
        self.emit(r(if k == K::F { 0xf0000053 } else { 0xf2000053 }, d, x, 0));
    }
    fn fp_out(&mut self, k: K, d: u32, x: u32) {
        self.emit(r(if k == K::F { 0xe0000053 } else { 0xe2000053 }, d, x, 0));
        self.normalize(k, d);
    }
    fn float(&mut self, op: B, k: K, d: u32, x: u32, y: u32) {
        use B::*;
        let fmt = if k == K::D { 1 << 25 } else { 0 };
        self.fp_in(k, 0, x);
        self.fp_in(k, 1, y);
        if op.comparison() {
            let (f, reverse) = match op {
                Eq | Ne => (2, false),
                Lt => (1, false),
                Le => (0, false),
                Gt => (1, true),
                Ge => (0, true),
                _ => unreachable!(),
            };
            let a = u32::from(reverse);
            self.emit(r(0xa0000053 | fmt | f << 12, d, a, 1 - a));
            if op == Ne {
                self.emit(i(0x4013, d, d, 1));
            }
        } else {
            let f = match op {
                Add => 0,
                Sub => 1,
                Mul => 2,
                Div => 3,
                _ => unreachable!(),
            };
            self.emit(r(0x7053 | fmt | f << 27, 0, 0, 1));
            self.fp_out(k, d, 0);
        }
    }
    fn conditional(&mut self, b: B, k: K, x: u32, y: u32) {
        use B::*;
        let u = if k.unsigned() { 2 } else { 0 };
        let (f, a, c) = match b {
            Eq => (EQ, x, y),
            Ne => (NE, x, y),
            Lt => (LT + u, x, y),
            Ge => (GE + u, x, y),
            Le => (GE + u, y, x),
            Gt => (LT + u, y, x),
            _ => unreachable!(),
        };
        self.emit(br(f, a, c, 12));
    }
}

impl Machine for Rv<'_> {
    const FP: u32 = FP;
    const SP: u32 = SP;
    const DISCARD: u32 = 0;
    const ARG: u32 = A0;
    const FIRST: u32 = 22;
    fn extract(&mut self, d: u32, x: u32, shift: u32, width: u32) {
        let left = 64 - width - shift;
        if left > 0 {
            self.shl(d, x, left as i64);
            self.shr(d, d, (64 - width) as i64);
        } else {
            self.shr(d, x, shift as i64);
        }
    }
    const COUNT: u32 = 10;
    fn encoder(&mut self) -> &mut Encoder {
        self.0
    }
    fn dispatch(&mut self, x: u32, t: &JumpTable, _near: bool) -> Option<usize> {
        self.add(A0, x, t.low.wrapping_neg());
        let at = (!t.covered).then(|| {
            self.imm(A1, t.labels.len() as i64);
            self.emit(br(LTU, A0, A1, 12));
            self.jump()
        });
        self.emit(0x297); // auipc t0,0
        self.add(5, 5, 28);
        self.shl(6, A0, 2);
        self.sum(6, 6, 5);
        self.mem(true, K::I, 6, 6, 0);
        self.sum(5, 5, 6);
        self.emit(i(0x67, 0, 5, 0));
        at
    }
    fn pos(&self) -> usize {
        self.0.bytes.len()
    }
    fn patch(&mut self, at: usize, dest: usize) -> Result<()> {
        patch(&mut self.0.bytes, at, dest)
    }
    fn mov(&mut self, d: u32, x: u32) {
        if d != x {
            self.emit(i(0x13, d, x, 0))
        }
    }
    fn imm(&mut self, d: u32, n: i64) {
        if signed12(n) {
            self.emit(i(0x13, d, 0, n));
        } else {
            let (hi, lo) = split(n);
            if let Ok(hi) = i32::try_from(hi) {
                self.emit(0x37 | d << 7 | hi as u32);
            } else {
                let shift = hi.trailing_zeros();
                self.imm(d, hi >> shift);
                self.shl(d, d, shift as i64);
            }
            if lo != 0 {
                self.emit(i(0x13, d, d, lo));
            }
        }
    }
    fn add(&mut self, d: u32, x: u32, n: i64) {
        if n == 0 {
            self.mov(d, x);
        } else if signed12(n) {
            self.emit(i(0x13, d, x, n));
        } else {
            let scratch = if x == 7 { 6 } else { 7 };
            self.imm(scratch, n);
            self.sum(d, x, scratch);
        }
    }
    fn write_bytes(&mut self, k: K, big: bool, x: u32, p: u32) {
        for j in 0..k.size() {
            let off = if big { k.size() - 1 - j } else { j };
            if j != 0 {
                self.emit(i(0x5013, 5, x, (j * 8) as i64));
            }
            self.mem(false, K::U8, if j == 0 { x } else { 5 }, p, off as i64);
        }
    }
    fn read_bytes(&mut self, k: K, big: bool, d: u32, p: u32) {
        // Keep byte loads on RV64 where unaligned loads can trap.
        // Accumulate in t0 even if the destination aliases the address.
        for j in 0..k.size() {
            let off = if big { j } else { k.size() - 1 - j };
            self.mem(true, K::U8, if j == 0 { 5 } else { 6 }, p, off as i64);
            if j != 0 {
                self.emit(i(0x1013, 5, 5, 8));
                self.emit(r(0x6033, 5, 5, 6));
            }
        }
        self.mov(d, 5);
    }
    fn mem(&mut self, load: bool, k: K, d: u32, base: u32, off: i64) {
        let off = if base == FP && off < 0 {
            self.0.stack_offset((-off) as usize)
        } else {
            off
        };
        let (hi, lo) = split(off);
        let x = if hi != 0 {
            self.add(7, base, hi);
            7
        } else {
            base
        };
        let bits = k.size().trailing_zeros() << 12;
        if load {
            let z = if matches!(k, K::U8 | K::U16 | K::U | K::F) {
                1 << 14
            } else {
                0
            };
            self.emit(i(0x03 | bits | z, d, x, lo));
        } else {
            self.emit(r(
                0x23 | bits | ((lo as u32) & 0xfe0) << 20,
                lo as u32 & 31,
                x,
                d,
            ));
        }
    }
    fn push(&mut self, x: u32) {
        self.add(SP, SP, -16);
        self.mem(false, K::L, x, SP, 0)
    }
    fn pop(&mut self, d: u32) {
        if d != 0 {
            self.mem(true, K::L, d, SP, 0);
        }
        self.add(SP, SP, 16)
    }
    fn address(&mut self, reg: u32, index: usize, func: bool) {
        let at = self.pair(reg, None);
        if func {
            self.0.functions.push((at, index));
        } else {
            self.0.globals.push((at, index));
        }
    }
    fn invoke(&mut self) {
        self.emit(i(0x67, RA, A0, 0));
    }
    fn call(&mut self, target: Option<usize>, n: usize) {
        if let Some(id) = target
            && self.0.uses_registers(id)
        {
            let at = self.pair(RA, Some(RA));
            self.0.functions.push((at, id));
            return;
        }
        self.imm(ARGS, n as i64);
        if let Some(id) = target {
            let at = self.pair(RA, Some(RA));
            self.0.functions.push((at, id));
        } else {
            self.mem(true, K::UL, 5, SP, (n * 16) as i64);
            self.emit(i(0x67, RA, 5, 0));
        }
        self.add(SP, SP, ((n + usize::from(target.is_none())) * 16) as i64);
    }
    fn jump(&mut self) -> usize {
        self.pair(5, Some(0))
    }
    fn jump_zero(&mut self, x: u32, _near: bool) -> usize {
        self.emit(br(NE, x, 0, 12));
        self.jump()
    }
    fn compare(&mut self, b: B, k: K, x: u32, y: u32, near: bool) -> usize {
        if k.real() {
            self.float(b, k, 5, x, y);
            self.jump_zero(5, near)
        } else {
            self.conditional(b, k, x, y);
            self.jump()
        }
    }
    fn normalize(&mut self, k: K, x: u32) {
        if k == K::I {
            self.emit(i(0x1b, x, x, 0));
        } else if k == K::U8 {
            self.emit(i(0x7013, x, x, 255));
        } else if k.size() < 8 {
            let bits = 64 - (k.size() as i64 * 8);
            self.shl(x, x, bits);
            self.emit(i(
                if k.unsigned() || k == K::F {
                    0x5013
                } else {
                    0x40005013
                },
                x,
                x,
                bits,
            ));
        }
    }
    fn cast(&mut self, a: K, b: K) {
        if a.real() {
            self.fp_in(a, 0, A0);
        }
        if a.real() && b.real() {
            if a != b {
                // FCVT quiets signaling NaNs and raises invalid, but canonicalizes
                // their representation. Retain the sign and high payload bits.
                self.emit(if a == K::D { 0x40107053 } else { 0x42000053 });
                self.emit(r(if b == K::D { 0xe2001053 } else { 0xe0001053 }, 5, 0, 0));
                self.shr(5, 5, 8);
                self.fp_out(b, 6, 0);
                let regular = self.forward(EQ, 5, 0);
                if a == K::D {
                    self.shr(5, A0, 63);
                    self.shl(5, 5, 31);
                    self.shl(A0, A0, 12);
                    self.shr(A0, A0, 41);
                } else {
                    self.shr(5, A0, 31);
                    self.shl(5, 5, 63);
                    self.shl(A0, A0, 41);
                    self.shr(A0, A0, 12);
                }
                self.emit(r(0x6033, 6, 6, 5));
                self.emit(r(0x6033, 6, 6, A0));
                self.here(regular);
                self.mov(A0, 6);
                return;
            }
        } else if b.real() {
            let fmt = if b == K::F { 0 } else { 1 << 25 };
            self.emit(r(0xd0007053 | fmt, 0, A0, 2 + u32::from(a.unsigned())));
        } else if a.real() {
            let fmt = if a == K::F { 0 } else { 1 << 25 };
            self.emit(r(0xc0001053 | fmt, A0, 0, 2 + u32::from(b.unsigned())));
        }
        if b.real() {
            self.fp_out(b, A0, 0)
        } else {
            self.normalize(b, A0)
        }
    }
    fn bin(&mut self, b: B, k: K, d: u32, x: u32, y: u32) {
        use B::*;
        if k.real() {
            self.float(b, k, d, x, y);
            return;
        }
        let u = u32::from(k.unsigned());
        if b.comparison() {
            if matches!(b, Eq | Ne) {
                self.emit(r(0x4033, d, x, y));
                if b == Eq {
                    self.emit(i(0x3013, d, d, 1))
                } else {
                    self.emit(r(0x3033, d, 0, d))
                }
            } else {
                let (p, q) = if matches!(b, Gt | Le) { (y, x) } else { (x, y) };
                self.emit(r(0x2033 | u << 12, d, p, q));
                if matches!(b, Ge | Le) {
                    self.emit(i(0x4013, d, d, 1));
                }
            }
            return;
        }
        let code = match b {
            Add => 0x33,
            Sub => 0x40000033,
            Mul => 0x02000033,
            MulHigh => 0x02003033,
            Div => 0x02004033 | u << 12,
            Rem => 0x02006033 | u << 12,
            And => 0x7033,
            Or => 0x6033,
            Xor => 0x4033,
            Shl => 0x1033,
            Shr => {
                if u == 1 {
                    0x5033
                } else {
                    0x40005033
                }
            }
            _ => unreachable!(),
        };
        let word = k.size() == 4 && !matches!(b, And | Or | Xor | MulHigh);
        self.emit(r(code | if word { 8 } else { 0 }, d, x, y));
        if !(word && k == K::I) {
            self.normalize(k, d);
        }
    }
    fn reciprocal(&mut self, op: B, d: u32, x: u32, p: division::Reciprocal) {
        self.imm(5, p.multiplier as i64);
        // A 32-bit signed numerator is sign extended and its multiplier
        // is zero extended, so their full product already includes the
        // top multiplier bit. The 64-bit case uses MULH or MULHU.
        let mul = if p.word {
            0x02000033
        } else if p.signed {
            0x02001033
        } else {
            0x02003033
        };
        self.emit(r(mul, 6, x, 5));
        let mut shift = i64::from(p.shift) + if p.word { 32 } else { 0 };
        if p.adjust {
            if p.signed {
                if !p.word {
                    self.sum(6, 6, x);
                }
            } else {
                if p.word {
                    self.shr(6, 6, 32);
                    shift -= 32;
                }
                self.diff(5, x, 6);
                self.shr(5, 5, 1);
                self.sum(6, 6, 5);
            }
        }
        if shift > 0 {
            self.emit(i(if p.signed { 0x40005013 } else { 0x5013 }, 6, 6, shift));
        }
        if p.signed {
            self.shr(5, x, 63);
            self.sum(6, 6, 5);
        }
        if op == B::Rem {
            self.imm(5, p.magnitude as i64);
            self.emit(r(0x02000033, 6, 6, 5));
            self.diff(d, x, 6);
        } else if p.negative {
            self.diff(d, 0, 6);
        } else {
            self.mov(d, 6);
        }
    }
    fn immediate(&mut self, b: B, k: K, n: i32, d: u32, x: u32) {
        use B::*;
        let num = i64::from(n);
        if matches!(b, Add | Sub) {
            self.add(d, x, if b == Sub { -num } else { num });
        } else if matches!(b, And | Or | Xor) && signed12(num) {
            let f = if b == And {
                7
            } else if b == Or {
                6
            } else {
                4
            };
            self.emit(i(0x13 | f << 12, d, x, num));
        } else if matches!(b, Shl | Shr) && (0..64).contains(&n) {
            self.emit(i(
                if b == Shl {
                    0x1013
                } else if k.unsigned() {
                    0x5013
                } else {
                    0x40005013
                },
                d,
                x,
                num,
            ));
        } else {
            self.imm(5, k.normalize(num));
            self.bin(b, k, d, x, 5);
            return;
        }
        self.normalize(k, d);
    }
    fn sqrt(&mut self, d: u32, x: u32) {
        self.fp_in(K::D, 0, x);
        self.emit(0x5a007053);
        self.fp_out(K::D, d, 0);
    }
    fn clz(&mut self, d: u32, x: u32) {
        // RV64G does not require the Zbb instructions.
        self.mov(5, x);
        self.imm(d, 64);
        let zero = self.forward(EQ, 5, 0);
        self.imm(d, 0);
        for n in [32, 16, 8, 4, 2, 1] {
            self.shr(6, 5, 64 - n);
            self.emit(br(NE, 6, 0, 12));
            self.add(d, d, n);
            self.shl(5, 5, n);
        }
        self.here(zero);
    }
    fn prologue(&mut self, f: &Function) -> usize {
        self.add(SP, SP, -16);
        self.mem(false, K::L, FP, SP, 0);
        self.mem(false, K::L, RA, SP, 8);
        self.mov(FP, SP);
        let (frame, va) = self.0.stack_frame(f);
        self.add(SP, SP, -(frame as i64));
        if self.0.register_params {
            for i in 0..f.params.len() {
                self.mem(
                    false,
                    K::UL,
                    Self::FIRST + i as u32,
                    FP,
                    -(((i + 1) * 8) as i64),
                );
            }
        }
        if va {
            self.shl(5, ARGS, 4);
            self.sum(5, FP, 5);
            for idx in 0..f.params.len() {
                self.mem(true, K::UL, A0, 5, -((idx * 16) as i64));
                self.mem(false, K::UL, A0, FP, -(((idx + 1) * 8) as i64));
            }
            // Compact the unnamed arguments, excluding the hidden result.
            self.add(A0, FP, 16 + 16 * i64::from(f.returns_record));
            self.mov(A1, A0);
            self.add(
                A2,
                ARGS,
                -(f.params.len() as i64 + i64::from(f.returns_record)),
            );
            let done = self.forward(GE, 0, A2);
            let start = self.pos();
            self.mem(true, K::UL, A3, A0, 0);
            self.mem(false, K::UL, A3, A1, 0);
            self.add(A0, A0, 16);
            self.add(A1, A1, 8);
            self.add(A2, A2, -1);
            self.back(NE, A2, 0, start);
            self.here(done);
            self.add(A1, A1, -8);
            self.mem(false, K::UL, A1, FP, -(frame as i64));
        }
        frame
    }
    fn ret(&mut self) {
        self.restore_frame();
        self.emit(i(0x67, 0, RA, 0));
    }
    fn restore_frame(&mut self) {
        self.mov(SP, FP);
        self.mem(true, K::L, FP, SP, 0);
        self.mem(true, K::L, RA, SP, 8);
        self.add(SP, SP, 16);
    }
    fn fixed_bytes(&mut self, n: usize, dst: u32, src: Option<u32>) -> bool {
        // No alignment is implied by a structure assignment or memmove.
        // The expression cache is disjoint from these scratch registers.
        const TEMP: [u32; 8] = [A3, A4, A5, A6, A7, 5, 6, 7];
        if n > TEMP.len() {
            return false;
        }
        if let Some(p) = src {
            for (i, &tmp) in TEMP[..n].iter().enumerate() {
                self.mem(true, K::U8, tmp, p, i as i64);
            }
        }
        for (i, &tmp) in TEMP[..n].iter().enumerate() {
            self.mem(
                false,
                K::U8,
                if src.is_some() { tmp } else { 0 },
                dst,
                i as i64,
            );
        }
        true
    }
    fn move_bytes(&mut self, fill: bool) {
        self.transfer(fill, true);
    }
    fn bytes(&mut self, b: Bytes) {
        self.memory(b)
    }
    fn vla(&mut self, op: Op, slot: usize) {
        self.dynamic(op, slot)
    }
    fn tls(&mut self) {
        self.thread_local()
    }
    fn atomic(&mut self, a: A) {
        self.atomic_op(a)
    }
    fn trap(&mut self, s: Sys) {
        self.system(s)
    }
}

pub(super) fn startup(
    e: &mut Encoder,
    n: usize,
    main: usize,
    finish: Option<usize>,
    inits: usize,
) -> Result<()> {
    if n > 3 {
        return Err(error(0, "invalid main signature"));
    }
    let mut a = Rv(e);
    a.imm(TOKEN, 16);
    a.mem(true, K::L, 19, SP, 0);
    a.add(20, SP, 8);
    a.shl(21, 19, 3);
    a.sum(21, 21, 20);
    a.add(21, 21, 8);
    for id in 0..inits {
        a.call(Some(id), 0);
    }
    for reg in 0..n {
        a.push(19 + reg as u32);
    }
    a.call(Some(main), n);
    if let Some(id) = finish {
        a.push(A0);
        a.call(Some(id), 0);
        a.pop(A0);
    }
    a.syscall(94);
    Ok(())
}
pub(super) fn function(e: &mut Encoder, f: &Function) -> Result<()> {
    if e.register_params
        && let Some(kind) = f.byte_primitive()
    {
        let mut a = Rv(e);
        for i in 0..f.params.len() as u32 {
            a.mov(A0 + i, Rv::FIRST + i);
        }
        a.memory(kind);
        a.emit(i(0x67, 0, RA, 0));
        return Ok(());
    }
    super::stack::function(Rv(e), f, super::stack::Reach::Long)
}
