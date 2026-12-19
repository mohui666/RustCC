//! AArch64 instruction selection for the shared typed IR. The frame pointer
//! addresses the same eight-byte local slots as the VM. Temporaries below
//! the frame use 16-byte stack slots so SP is always suitably aligned.
use super::stack::{Machine, Reach};
use super::*;
mod darwin;
mod lanes;
mod locals;
mod loops;
mod memory;
const FIXED_BYTES: usize = 8 * 16;
mod registers;
mod system;
#[cfg(not(target_os = "none"))]
mod windows;
#[cfg(not(target_os = "none"))]
pub(super) use windows::{win_api, win_thread};
// A positive divisor of the form 2^h +/- 2^l permits a remainder
// with two shifted additions/subtractions instead of a literal and MSUB.
fn shifted_remainder(magnitude: u64) -> Option<(bool, u32, u32)> {
    let lo = magnitude.trailing_zeros();
    let odd = magnitude >> lo;
    let (add, top) = if (odd - 1).is_power_of_two() {
        (false, odd - 1)
    } else {
        let higher = odd.checked_add(1)?;
        if !higher.is_power_of_two() {
            return None;
        }
        (true, higher)
    };
    let hi = lo + top.trailing_zeros();
    (hi < 64).then_some((add, lo, hi))
}
fn reciprocal_factor(p: division::Reciprocal, b: B) -> i64 {
    let m = p.multiplier as i64;
    if p.negative && b == B::Div {
        m.wrapping_neg()
    } else {
        m
    }
}

// Logical immediates consist of a rotated run of ones repeated in every
// 2, 4, 8, 16, 32 or 64-bit element. Find the fundamental period, then
// reject any element with more than one run.
fn logical_mask(mut bits: u64, word: bool) -> Option<u32> {
    if word {
        bits = (bits as u32 as u64) * 0x100000001;
    }
    if bits == 0 || bits == u64::MAX {
        return None;
    }
    let mut width = 64;
    while width > 2 && bits.rotate_right(width / 2) == bits {
        width /= 2;
    }
    let transitions = bits & !bits.rotate_left(1);
    if transitions.count_ones() != 64 / width {
        return None;
    }
    let start = transitions.trailing_zeros();
    let ones = bits.rotate_right(start).trailing_ones();
    let imms = ((128 - 2 * width) | (ones - 1)) & 63;
    let immr = width.wrapping_sub(start) & (width - 1);
    Some((u32::from(width == 64) << 22) | immr << 16 | imms << 10)
}

fn condition(op: B, k: K) -> u32 {
    use B::*;
    // FCMP produces unordered NZCV=0011, so use MI and LS for < and <=.
    match op {
        Eq => 0,
        Ne => 1,
        Lt if k.real() => 4,
        Lt if k.unsigned() => 3,
        Lt => 11,
        Le if k.unsigned() || k.real() => 9,
        Le => 13,
        Gt if k.unsigned() => 8,
        Gt => 12,
        Ge if k.unsigned() => 2,
        Ge => 10,
        _ => unreachable!(),
    }
}

struct Arm<'a> {
    e: &'a mut Encoder,
    pushed: Option<(usize, u32)>,
    locals: locals::Locals,
}

pub(super) fn word(bytes: &[u8], at: usize) -> Result<u32> {
    let bad = || error(0, "invalid AArch64 relocation");
    let b = bytes.get(at..at + 4).ok_or_else(bad)?;
    Ok(u32::from_le_bytes(b.try_into().map_err(|_| bad())?))
}
pub(super) fn patch(bytes: &mut [u8], at: usize, dest: usize) -> Result<()> {
    let insn = word(bytes, at)?;
    if insn & 0x9f00_0000 == 0x9000_0000 {
        let next = word(bytes, at + 4)?;
        let reg = insn & 31;
        if next != (0x91000000 | reg << 5 | reg) {
            return Err(error(0, "invalid AArch64 address pair"));
        }
        let delta = (dest >> 12) as i64 - (at >> 12) as i64;
        if !(-(1 << 20)..1 << 20).contains(&delta) {
            return Err(error(0, "AArch64 page out of range"));
        }
        let imm = delta as u32 & 0x1fffff;
        let adrp = insn | (imm & 3) << 29 | (imm >> 2) << 5;
        let add = next | ((dest & 4095) as u32) << 10;
        bytes[at..at + 4].copy_from_slice(&adrp.to_le_bytes());
        bytes[at + 4..at + 8].copy_from_slice(&add.to_le_bytes());
        return Ok(());
    }
    let (bits, shift) = if insn & 0x7c00_0000 == 0x1400_0000 {
        (26, 0)
    } else if insn & 0x7e00_0000 == 0x3600_0000 {
        (14, 5)
    } else {
        (19, 5)
    };
    let delta = dest as i64 - at as i64;
    let limit = 1i64 << (bits + 1);
    if !(-limit..limit).contains(&delta) || delta & 3 != 0 {
        return Err(error(0, "AArch64 branch out of range"));
    }
    let result = insn | ((delta as u32 >> 2) & ((1 << bits) - 1)) << shift;
    bytes[at..at + 4].copy_from_slice(&result.to_le_bytes());
    Ok(())
}

impl Arm<'_> {
    fn literal(&mut self, temp: u32, v: i64) -> u32 {
        if let Some(r) = self.locals.literal(v) {
            return r;
        }
        self.imm(temp, v);
        temp
    }
    fn process_input(&mut self, d: u32, field: u32) {
        if let Some(base) = self.e.process {
            self.raw_address(d, base + field as usize * 8, false);
            self.mem(true, K::UL, d, d, 0);
        } else {
            self.mov(d, 20 + field);
        }
    }
    fn raw_address(&mut self, reg: u32, index: usize, func: bool) {
        let pos = self.pos();
        if func {
            self.e.functions.push((pos, index));
        } else {
            self.e.globals.push((pos, index));
        }
        self.code(&[0x90000000 | reg, 0x91000000 | reg << 5 | reg]);
    }
    fn emit(&mut self, w: u32) {
        self.e.raw(&w.to_le_bytes());
    }
    fn code(&mut self, words: &[u32]) {
        for &w in words {
            self.emit(w);
        }
    }
    fn hole(&mut self, opcode: u32) -> usize {
        let at = self.pos();
        self.emit(opcode);
        at
    }
    fn here(&mut self, at: usize) {
        let dest = self.pos();
        patch(&mut self.e.bytes, at, dest).expect("short local branch");
        self.pushed = None;
    }
    fn back(&mut self, opcode: u32, start: usize) {
        let at = self.hole(opcode);
        patch(&mut self.e.bytes, at, start).expect("short local loop");
    }
    fn jump_flags(&mut self, cond: u32, near: bool) -> usize {
        if near {
            self.hole(0x54000000 | (cond ^ 1))
        } else {
            self.emit(0x54000040 | cond);
            self.jump()
        }
    }
    fn float_in(&mut self, k: K, r: u32) {
        self.emit((if k == K::F { 0x1e270000 } else { 0x9e670000 }) | r << 5 | r);
    }
    fn float_out(&mut self, k: K) {
        self.emit(if k == K::F { 0x1e260000 } else { 0x9e660000 });
    }
    fn extend(&mut self, d: u32, r: u32, k: K) {
        let op = match k {
            K::I8 => 0x93401c00,
            K::I16 => 0x93403c00,
            K::I => 0x93407c00,
            K::U8 => 0xd3401c00,
            K::U16 => 0xd3403c00,
            K::U | K::F => 0xd3407c00,
            _ => return self.mov(d, r),
        };
        self.emit(op | r << 5 | d);
    }
    fn binary(&mut self, op: B, k: K, d: u32, x: u32, y: u32, flags: bool) {
        use B::*;
        if k.real() {
            let prec = u32::from(k == K::D) << 22;
            let mov = if k == K::F { 0x1e270000 } else { 0x9e670000 };
            self.emit(mov | x << 5);
            self.emit(mov | y << 5 | 1);
            self.emit(
                prec | match op {
                    Add => 0x1e212800,
                    Sub => 0x1e213800,
                    Mul => 0x1e210800,
                    Div => 0x1e211800,
                    _ => 0x1e212000,
                },
            );
            if !op.comparison() {
                self.emit((if k == K::F { 0x1e260000 } else { 0x9e660000 }) | d);
                return;
            }
        } else if !op.comparison() {
            let div = if k.unsigned() { 0x9ac00800 } else { 0x9ac00c00 };
            let word = match op {
                Add => 0x8b000000,
                Sub => 0xcb000000,
                Mul => 0x9b007c00,
                MulHigh => 0x9bc07c00,
                Div => div,
                Rem => {
                    let mask = if k == K::U { 0x7fff_ffff } else { u32::MAX };
                    self.emit((div & mask) | y << 16 | x << 5 | 2);
                    self.emit((0x9b008040 & mask) | y << 16 | x << 10 | d);
                    if k != K::U {
                        self.normalize(k, d);
                    }
                    return;
                }
                And => 0x8a000000,
                Or => 0xaa000000,
                Xor => 0xca000000,
                Shl => 0x9ac02000,
                Shr if k.unsigned() => 0x9ac02400,
                Shr => 0x9ac02800,
                _ => unreachable!(),
            };
            let narrow = k == K::U && op != MulHigh;
            let base = if narrow { word & 0x7fff_ffff } else { word };
            self.emit(base | y << 16 | x << 5 | d);
            if !narrow {
                self.normalize(k, d);
            }
            return;
        } else {
            let cmp = if k.size() == 4 {
                0x6b00001f
            } else {
                0xeb00001f
            };
            self.emit(cmp | y << 16 | x << 5);
        }
        if !flags {
            self.emit(0x9a9f07e0 | ((condition(op, k) ^ 1) << 12) | d);
        }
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
    let mut a = Arm {
        e,
        pushed: None,
        locals: locals::Locals::default(),
    };
    // Linux initial stack: argc, argv[], NULL, envp[]. x19 is the TLS token.
    a.imm(19, 16);
    #[cfg(not(target_os = "none"))]
    if a.e.target.is_windows() {
        a.win_runtime("win_args", 0);
        for i in 0..3 {
            a.mem(true, K::UL, 20 + i, 0, 8 * i as i64);
        }
    }
    if a.e.target.is_macos() {
        // dyld calls the LC_MAIN entry point with argc, argv, envp.
        a.mov(20, 0);
        a.mov(21, 1);
        a.mov(22, 2);
        a.imm(23, 0);
    } else if a.e.target.is_linux() {
        a.code(&[0xf94003f4, 0x910023f5, 0x8b140eb6, 0x910022d6]);
    }
    if let Some(base) = a.e.process {
        a.raw_address(0, base, false);
        for i in 0..3 {
            a.mem(false, K::UL, 20 + i, 0, i64::from(i) * 8);
        }
    }
    for id in 0..inits {
        a.call(Some(id), 0);
    }
    for r in 0..n {
        a.push(20 + r as u32);
    }
    a.call(Some(main), n);
    if let Some(id) = finish {
        a.push(0);
        a.call(Some(id), 0);
        a.pop(0);
    }
    #[cfg(not(target_os = "none"))]
    if a.e.target.is_windows() {
        a.push(0);
        a.win_runtime("ExitProcess", 1);
        a.emit(0xd4200000);
        return Ok(());
    }
    if a.e.target.is_macos() {
        a.import("_exit");
    } else {
        a.syscall(94);
    }
    Ok(())
}

fn reverse(k: K) -> u32 {
    match k {
        K::U16 => 0x5ac00400,
        K::U => 0x5ac00800,
        K::UL => 0xdac00c00,
        _ => unreachable!(),
    }
}

impl Machine for Arm<'_> {
    const FP: u32 = 29;
    const SP: u32 = 31;
    const DISCARD: u32 = 31;
    const ARG: u32 = 0;
    const FIRST: u32 = 4;
    const MASK_BRANCH: bool = true;
    fn masked_branch(&mut self, x: u32, bits: u64, zero: bool, range: Reach) -> usize {
        if range == Reach::Bit && bits.is_power_of_two() {
            let bit = bits.trailing_zeros();
            return self.hole(
                0x36000000 | (bit & 32) << 26 | u32::from(!zero) << 24 | (bit & 31) << 19 | x,
            );
        }
        // TST Xn, #mask, or a register mask if the bits do not form a
        // logical immediate. A 32-bit mask already has a zero high half.
        if let Some(imm) = logical_mask(bits, false) {
            self.emit(0xf200001f | imm | x << 5);
        } else {
            let mask = self.literal(2, bits as i64);
            self.emit(0xea00001f | mask << 16 | x << 5);
        }
        self.jump_flags(u32::from(zero), range != Reach::Long)
    }
    const POST_INDEXED: bool = true;
    fn post_load(&mut self, d: u32, base: u32, k: K, delta: i32) {
        debug_assert_ne!(base, d);
        let load = (memory::load_encoding(k) & !0x01000000) | 0x400;
        self.emit(load | (delta as u32 & 511) << 12 | base << 5 | d);
    }
    fn extract(&mut self, d: u32, x: u32, shift: u32, width: u32) {
        self.emit(0xd3400000 | shift << 16 | (shift + width - 1) << 10 | x << 5 | d);
    }
    const COUNT: u32 = 12;
    fn evaluation_base(&self) -> u32 {
        if self.locals.frameless {
            10
        } else {
            Self::FIRST
        }
    }
    fn capacity(&self) -> u32 {
        if self.locals.leaf || !self.locals.scratch.is_empty() {
            6
        } else {
            Self::COUNT
        }
    }
    fn encoder(&mut self) -> &mut Encoder {
        self.e
    }
    fn dispatch(&mut self, x: u32, t: &JumpTable, near: bool) -> Option<usize> {
        let x = if t.low == 0 {
            x
        } else {
            self.add(0, x, t.low.wrapping_neg());
            0
        };
        let at = (!t.covered).then(|| {
            if t.labels.len() < 4096 {
                self.emit(0xf100001f | (t.labels.len() as u32) << 10 | x << 5); // cmp index,#length
            } else {
                self.imm(1, t.labels.len() as i64);
                self.emit(0xeb01001f | x << 5);
            }
            if near {
                self.hole(0x54000002)
            } else {
                self.emit(0x54000043); // b.lo over the full-range default branch
                self.jump()
            }
        });
        self.code(&[
            0x10000090,           // adr x16,table
            0xb8a07a11 | x << 16, // ldrsw x17,[x16,index,lsl #2]
            0x8b110210,
            0xd61f0200, // add x16,x16,x17; br x16
        ]);
        at
    }
    fn pos(&self) -> usize {
        self.e.bytes.len()
    }
    fn mov(&mut self, to: u32, from: u32) {
        if to != from {
            self.emit(if to == 31 || from == 31 {
                0x91000000 | from << 5 | to
            } else {
                0xaa0003e0 | from << 16 | to
            });
        }
    }
    // Prefer MOVN for negative constants with sign-extended upper lanes.
    fn imm(&mut self, r: u32, val: i64) {
        let mut bits = val as u64;
        let neg = bits.count_ones() > 32;
        if neg {
            bits = !bits;
        }
        if bits > 0xffff
            && let Some(mask) = logical_mask(val as u64, false)
        {
            self.emit(0xb20003e0 | mask | r);
            return;
        }
        let lane = (bits.trailing_zeros() / 16).min(3);
        let part = |i: u32| ((bits >> (16 * i)) as u32) & 0xffff;
        self.emit((if neg { 0x92800000 } else { 0xd2800000 }) | lane << 21 | part(lane) << 5 | r);
        for i in lane + 1..4 {
            if part(i) != 0 {
                let data = if neg { !part(i) & 0xffff } else { part(i) };
                self.emit(0xf2800000 | i << 21 | data << 5 | r);
            }
        }
    }
    fn add(&mut self, to: u32, from: u32, n: i64) {
        let size = n.unsigned_abs();
        if n == 0 {
            self.mov(to, from);
            return;
        }
        let minus = if n < 0 { 1 << 30 } else { 0 };
        if size < 4096 {
            self.emit(0x91000000 | minus | (size as u32) << 10 | from << 5 | to);
        } else if size < 1 << 24 {
            self.emit(0x91400000 | minus | ((size >> 12) as u32) << 10 | from << 5 | to);
            if size & 4095 != 0 {
                self.emit(0x91000000 | minus | (size as u32 & 4095) << 10 | to << 5 | to);
            }
        } else {
            self.imm(16, size as i64);
            self.emit(0x8b306000 | minus | from << 5 | to);
        }
    }
    fn source_reg(&self, slot: usize, k: K) -> Option<u32> {
        let reg = self.locals.slot(slot)?;
        super::slots::same_scalar(self.locals.kind(reg)?, k).then_some(reg)
    }
    fn read_reg(&self, slot: usize, k: K, tail: &[super::super::ir::Op]) -> Option<u32> {
        let r = self.locals.slot(slot)?;
        if self
            .locals
            .kind(r)
            .is_some_and(|t| super::slots::same_scalar(t, k))
        {
            return Some(r);
        }
        // SMULL sign extends both inputs. No later use needs the high
        // bits of the dividend when computing just this quotient.
        if k == K::I
            && let [Kst(n), Bin(B::Div, K::I), ..] = *tail
            && let Some(p) = division::Reciprocal::new(k, n)
            && !p.adjust
        {
            return Some(r);
        }
        None
    }
    fn global_reg(&self, off: usize) -> Option<u32> {
        self.locals.address(off)
    }
    fn constant_reg(&self, v: i64) -> Option<u32> {
        self.locals.literal(v)
    }
    fn local_reg(&self, slot: usize) -> Option<u32> {
        self.locals.slot(slot)
    }
    fn push(&mut self, r: u32) {
        self.emit(0xf81f0fe0 | r);
        self.pushed = Some((self.pos(), r));
    }
    fn pop(&mut self, r: u32) {
        if let Some((at, src)) = self.pushed.take()
            && at == self.pos()
        {
            self.e.bytes.truncate(at - 4);
            if r != 31 {
                self.mov(r, src);
            }
            return;
        }
        self.emit(0xf84107e0 | r);
    }
    fn address(&mut self, reg: u32, index: usize, func: bool) {
        if !func && let Some(src) = self.locals.address(index) {
            self.mov(reg, src);
        } else {
            self.raw_address(reg, index, func);
        }
    }
    fn protect_call(&mut self, pc: usize, restore: bool) {
        if let Some(&(site, masks)) = self.locals.call_spills.last()
            && site == pc
        {
            let mut regs = masks[usize::from(restore)];
            while regs != 0 {
                let i = regs.trailing_zeros();
                let slot = self.locals.scratch[i as usize].0;
                self.raw_memory(restore, K::UL, locals::TEMP[i as usize], 29, -(slot as i64));
                regs &= regs - 1;
            }
            if restore {
                self.locals.call_spills.pop();
            }
        }
    }
    fn invoke(&mut self) {
        self.emit(0xd63f0000);
    } // blr x0
    fn call(&mut self, target: Option<usize>, n: usize) {
        if let Some(id) = target
            && self.e.uses_registers(id)
        {
            self.e.functions.push((self.e.bytes.len(), id));
            self.emit(0x94000000);
            return;
        }
        self.imm(15, n as i64);
        if let Some(id) = target {
            self.e.functions.push((self.e.bytes.len(), id));
            self.emit(0x94000000);
        } else {
            self.mem(true, K::UL, 16, 31, (n * 16) as i64);
            self.emit(0xd63f0200);
        }
        self.add(31, 31, ((n + usize::from(target.is_none())) * 16) as i64);
    }
    fn extend_to(&mut self, k: K, d: u32, x: u32) {
        self.extend(d, x, k);
    }
    fn normalize(&mut self, k: K, r: u32) {
        self.extend(r, r, k);
    }
    fn cast(&mut self, a: K, b: K) {
        if a == b {
            return;
        }
        if a.real() {
            self.float_in(a, 0);
            if b.real() {
                self.emit(if a == K::F { 0x1e22c000 } else { 0x1e624000 });
                self.float_out(b);
            } else {
                self.emit(0x9e380000 | u32::from(b.unsigned()) << 16 | u32::from(a == K::D) << 22);
                self.normalize(b, 0);
            }
        } else if b.real() {
            self.emit(0x9e220000 | u32::from(a.unsigned()) << 16 | u32::from(b == K::D) << 22);
            self.float_out(b);
        } else {
            self.normalize(b, 0);
        }
    }
    // A shifted or multiplied operand is consumed immediately. If the
    // second value follows it, only borrow an unaliased register and
    // commute an operation whose integer result is order independent.
    fn fused_operand(
        &self,
        op: super::super::ir::Op,
        tail: &[super::super::ir::Op],
    ) -> Option<(B, Option<u32>)> {
        use B::*;
        let (first, k, n) = match op {
            Immediate(b, k, n) => (b, k, n),
            Bin(Mul, k) => (Mul, k, 0),
            _ => return None,
        };
        if !matches!(k, K::I | K::U | K::L | K::UL) {
            return None;
        }
        let (user, t, y) = match *tail {
            [Bin(b, t), ..] => (b, t, None),
            [Local(s, u), Bin(b, t), ..] if b != Sub && !u.real() => {
                let r = if u.size() == 4 && k.size() == 4 {
                    self.local_reg(s)
                } else {
                    self.source_reg(s, u)
                };
                (b, t, Some(r?))
            }
            _ => return None,
        };
        if k != t {
            return None;
        }
        match first {
            Mul if matches!(user, Add | Sub) => {}
            Shl | Shr
                if (0..(k.size() * 8) as i32).contains(&n)
                    && matches!(user, Add | Sub | Or | And | Xor) => {}
            _ => return None,
        }
        Some((user, y))
    }
    fn fused(
        &mut self,
        op: super::super::ir::Op,
        user: B,
        d: u32,
        x: u32,
        y: u32,
        factor: Option<u32>,
    ) {
        use B::*;
        let (first, k, n) = match op {
            Immediate(b, k, n) => (b, k, n),
            Bin(Mul, k) => (Mul, k, 0),
            _ => unreachable!(),
        };
        let sf = if k.size() == 8 { 1 << 31 } else { 0 };
        if first == Mul && !(n > 0 && n.count_ones() == 1) {
            let m = factor.unwrap_or_else(|| self.literal(16, n as i64));
            self.emit(
                sf | 0x1b000000 | m << 16 | u32::from(user == Sub) << 15 | y << 10 | x << 5 | d,
            );
        } else {
            let shift = if first == Mul {
                n.trailing_zeros()
            } else {
                n as u32
            };
            let mode = if first != Shr {
                0
            } else if k.unsigned() {
                1
            } else {
                2
            };
            let opcode = match user {
                Add => 0x0b000000,
                Sub => 0x4b000000,
                And => 0x0a000000,
                Or => 0x2a000000,
                Xor => 0x4a000000,
                _ => unreachable!(),
            };
            self.emit(sf | opcode | mode << 22 | x << 16 | shift << 10 | y << 5 | d);
        }
        if k == K::I {
            self.normalize(k, d);
        }
    }
    // A W-register operation preserves the low word and clears the high
    // word. Omit SXTW only where the next consumer ignores those high bits.
    fn result_kind(&self, b: B, k: K, tail: &[super::super::ir::Op]) -> K {
        if k != K::I
            || !matches!(
                b,
                B::Add | B::Sub | B::Mul | B::And | B::Or | B::Xor | B::Shl
            )
        {
            return k;
        }
        let low = match tail {
            [Jz(_), ..] => true,
            [Store(t), Pop, ..] | [StoreAt(t, _), ..] => t.size() <= 4,
            [Save(s, t), rest @ ..] => {
                t.size() <= 4
                    && self.locals.slot(*s).is_none()
                    && rest.first() != Some(&Local(*s, *t))
            }
            [Cast(_, t), ..] => !t.real() && (t.size() < 4 || *t == K::U),
            [Immediate(op, K::I | K::U, _), ..] => matches!(
                op,
                B::Add | B::Sub | B::Mul | B::Shl | B::And | B::Or | B::Xor
            ),
            [Bin(cmp, K::I | K::U), ..] | [Kst(_) | Local(..), Bin(cmp, K::I | K::U), ..] => {
                cmp.comparison()
            }
            _ => false,
        };
        if low { K::U } else { k }
    }
    fn immediate(&mut self, op: B, k: K, n: i32, d: u32, x: u32) {
        if op.comparison() && !k.real() && n.unsigned_abs() < 4096 {
            if op == B::Lt && n == 0 && matches!(k, K::I | K::L) {
                self.emit((if k == K::I { 0x531f7c00 } else { 0xd37ffc00 }) | x << 5 | d);
                return;
            }
            let sf = if k.size() == 4 { 0 } else { 1 << 31 };
            let cmp = sf | if n >= 0 { 0x7100001f } else { 0x3100001f };
            self.emit(cmp | n.unsigned_abs() << 10 | x << 5);
            self.emit(0x9a9f07e0 | ((condition(op, k) ^ 1) << 12) | d);
            return;
        }
        let word = k == K::U;
        let sf = if word { 0 } else { 1 << 31 };
        let insn = match op {
            B::Add | B::Sub if !k.real() => {
                let v = if op == B::Add { n as i64 } else { -(n as i64) };
                let size = v.unsigned_abs();
                if word && (size < 4096 || size < 1 << 24 && size & 4095 == 0) {
                    let imm = if size < 4096 {
                        size as u32
                    } else {
                        1 << 12 | (size >> 12) as u32
                    };
                    0x11000000 | u32::from(v < 0) << 30 | imm << 10
                } else {
                    self.add(d, x, v);
                    self.normalize(k, d);
                    return;
                }
            }
            B::Shl if k == K::I && (0..32).contains(&n) => {
                let s = n as u32;
                self.emit(0x93400000 | ((64 - s) & 63) << 16 | (31 - s) << 10 | x << 5 | d);
                return;
            }
            B::Shl | B::Shr if !k.real() && (0..if word { 32 } else { 64 }).contains(&n) => {
                let n = n as u32;
                let width = if word { 32 } else { 64 };
                let (r, s) = if op == B::Shl {
                    ((width - n) & (width - 1), width - 1 - n)
                } else {
                    (n, width - 1)
                };
                let kind = if op == B::Shr && !k.unsigned() {
                    0x13000000
                } else {
                    0x53000000
                };
                kind | sf | u32::from(!word) << 22 | r << 16 | s << 10
            }
            B::Mul if !k.real() && n > 0 && n.count_ones() == 1 => {
                self.immediate(B::Shl, k, n.trailing_zeros() as i32, d, x);
                return;
            }
            B::Mul if !k.real() && n.abs_diff(1).is_power_of_two() => {
                let shift = n.abs_diff(1).trailing_zeros();
                sf | 0x0b000000 | u32::from(n < 1) << 30 | x << 16 | shift << 10
            }
            B::And | B::Or | B::Xor
                if !k.real()
                    && let Some(field) = logical_mask(n as u64, word) =>
            {
                let opcode = match op {
                    B::And => 0x12000000,
                    B::Or => 0x32000000,
                    _ => 0x52000000,
                };
                sf | opcode | field
            }
            _ => {
                let reg = self.literal(1, n as i64);
                self.binary(op, k, d, x, reg, false);
                return;
            }
        };
        self.emit(insn | x << 5 | d);
        if !word && !(k == K::I && (op == B::Shr || op == B::And && n >= 0)) {
            self.normalize(k, d);
        }
    }
    fn reciprocal(&mut self, op: B, d: u32, x: u32, p: division::Reciprocal) {
        // x16 and x17 are scratch registers, including when the quotient
        // is assigned back to the register holding the dividend.
        let negative = op == B::Div && p.negative;
        let m = self.literal(16, reciprocal_factor(p, op));
        let mul = match (p.word, p.signed) {
            (true, true) if !p.adjust => 0x9b207c11, // smull
            (true, true) => 0x9b007c11,              // mul with full sign-extended dividend
            (true, false) => 0x9bb07c11,             // umull
            (false, true) => 0x9b507c11,             // smulh
            (false, false) => 0x9bd07c11,            // umulh
        };
        self.emit((mul & !(31 << 16)) | m << 16 | x << 5);
        let mut shift = u32::from(p.shift) + if p.word { 32 } else { 0 };
        if p.adjust {
            if p.signed {
                if !p.word {
                    if !negative {
                        self.emit(0x8b000231 | x << 16);
                    } else if p.multiplier > 1 << 63 {
                        self.emit(0xcb000231 | x << 16);
                    }
                }
            } else {
                if p.word {
                    self.emit(0xd360fe31);
                    shift -= 32;
                }
                self.emit(0xcb110010 | x << 5); // sub x16,x,x17
                self.emit(0x8b500631); // add x17,x17,x16,lsr #1
            }
        }
        let q = if op == B::Rem { 17 } else { d };
        let out = if p.signed { 17 } else { q };
        if shift > 0 {
            let kind = if p.signed { 0x9340fc00 } else { 0xd340fc00 };
            self.emit(kind | shift << 16 | 17 << 5 | out);
        } else {
            self.mov(out, 17);
        }
        if p.signed {
            // A negative divisor has already negated the multiplier.
            // Round negative products up to truncate toward zero.
            let sign = if negative || op == B::Div && p.word && !p.adjust {
                17
            } else {
                x
            };
            self.emit(0x8b40fc00 | sign << 16 | 17 << 5 | q);
        }
        if op == B::Rem {
            if let Some((add, lo, hi)) = shifted_remainder(p.magnitude) {
                let first = if add { 0x8b000000 } else { 0xcb000000 };
                self.emit(first | 17 << 16 | lo << 10 | x << 5 | 16);
                self.emit(0xcb000000 | 17 << 16 | hi << 10 | 16 << 5 | d);
                return;
            }
            let den = self.literal(16, p.magnitude as i64);
            self.emit(0x9b008000 | den << 16 | x << 10 | 17 << 5 | d); // msub d,x17,den,x
        }
    }
    fn div_shift(&mut self, b: B, k: K, d: u32, x: u32, s: u32) {
        if s == 0 {
            if b == B::Div {
                self.mov(d, x);
            } else {
                self.imm(d, 0);
            }
            return;
        }
        if k.unsigned() {
            if b == B::Div {
                self.emit(0xd340fc00 | s << 16 | x << 5 | d);
            } else {
                self.emit(0xd3400000 | (s - 1) << 10 | x << 5 | d);
            }
            return;
        }
        // Arithmetic right shift rounds downward. Bias negative
        // dividends by 2^s-1 so that C division rounds toward zero.
        let sign = if s == 1 {
            x
        } else {
            self.emit(0x937ffc01 | x << 5); // asr x1,x,#63
            1
        };
        self.emit(0x8b400001 | sign << 16 | (64 - s) << 10 | x << 5); // add x1,x,sign,lsr #(64-s)
        if b == B::Div {
            self.emit(0x9340fc20 | s << 16 | d);
        } else {
            let mask = logical_mask(u64::MAX << s, false).unwrap();
            self.emit(0x92000021 | mask);
            self.emit(0xcb010000 | x << 5 | d);
        }
    }
    fn indexed(
        &mut self,
        d: u32,
        base: u32,
        index: u32,
        stride: i32,
        load: Option<super::super::ir::Op>,
    ) {
        let value = match load {
            Some(Load(k) | ReadBytes(k, _)) => Some(k),
            _ => None,
        };
        if let Some(k) = value
            && (stride == 1 || stride == k.size() as i32)
        {
            let size = k.size().trailing_zeros() << 30;
            let opc = if matches!(k, K::I8 | K::I16 | K::I) {
                2
            } else {
                1
            };
            let scale = u32::from(stride != 1) << 12;
            self.emit(0x38206800 | size | opc << 22 | scale | index << 16 | base << 5 | d);
        } else {
            if stride > 0 && stride.count_ones() == 1 {
                self.emit(0x8b000000 | index << 16 | stride.trailing_zeros() << 10 | base << 5 | d);
            } else {
                let multiplier = self.literal(2, i64::from(stride));
                self.emit(0x9b000000 | multiplier << 16 | base << 10 | index << 5 | d);
            }
            if let Some(k) = value {
                self.mem(true, k, d, d, 0);
            }
        }
        if let Some(ReadBytes(k, true)) = load {
            self.emit(reverse(k) | d << 5 | d);
        }
    }
    fn prologue(&mut self, f: &Function) -> usize {
        let (size, va) = self.e.stack_frame(f);
        self.save_locals(f, size);
        if va {
            self.emit(0x8b0f13a9); // x9 = FP + 16*argc
        }
        for i in 0..f.params.len() {
            if va {
                self.mem(true, K::UL, 0, 9, -((i * 16) as i64));
                self.mem(false, K::UL, 0, 29, -(((i + 1) * 8) as i64));
            } else if self.e.register_params {
                self.mem(
                    false,
                    K::UL,
                    Self::FIRST + i as u32,
                    29,
                    -(((i + 1) * 8) as i64),
                );
            } else if let Some(r) = self.locals.slot((i + 1) * 8) {
                self.mem(true, K::UL, r, 29, self.e.stack_offset((i + 1) * 8));
                if let Some(k) = self.locals.kind(r) {
                    self.normalize(k, r);
                }
            }
        }
        if va {
            // Compact just the unnamed arguments into consecutive 8-byte
            // values, low addresses first. A hidden result pointer is last.
            self.add(9, 29, 16 + 16 * i64::from(f.returns_record));
            self.mov(10, 9);
            self.add(
                11,
                15,
                -(f.params.len() as i64 + i64::from(f.returns_record)),
            );
            let empty = self.hole(0xb400000b);
            let start = self.pos();
            self.code(&[0xf841052c, 0xf800854c, 0xd100056b]);
            self.back(0xb500000b, start);
            self.here(empty);
            self.add(10, 10, -8);
            self.mem(false, K::UL, 10, 29, -(size as i64));
        }
        size
    }
    fn ret(&mut self) {
        self.restore_frame();
        self.emit(0xd65f03c0);
    }
    fn restore_frame(&mut self) {
        if self.locals.frameless {
            return;
        }
        self.preserve(true);
        if self.locals.adjust.is_none() {
            self.emit(0x910003bf);
        }
        self.emit(0xa8c17bfd);
    }
    fn mem(&mut self, load: bool, k: K, r: u32, base: u32, off: i64) {
        Arm::mem(self, load, k, r, base, off);
    }
    fn write_bytes(&mut self, k: K, big: bool, x: u32, p: u32) {
        if big {
            self.emit(reverse(k) | x << 5 | 2);
            self.mem(false, k, 2, p, 0);
        } else {
            self.mem(false, k, x, p, 0);
        }
    }
    fn read_bytes(&mut self, k: K, big: bool, d: u32, p: u32) {
        self.mem(true, k, d, p, 0);
        if big {
            self.emit(reverse(k) | d << 5 | d);
        }
    }
    fn lane_prefix(&mut self, f: &Function, pc: usize) {
        if let Some(p) = super::lanes::Lanes::parse(f, pc) {
            self.neon_prefix(&p);
        }
    }
    fn counted(&mut self, ops: &[super::super::ir::Op]) -> Option<usize> {
        Arm::counted(self, ops)
    }
    fn fixed_bytes(&mut self, n: usize, dst: u32, src: Option<u32>) -> bool {
        self.fixed_size(n, dst, src)
    }
    fn move_bytes(&mut self, fill: bool) {
        Arm::move_bytes(self, fill);
    }
    fn bytes(&mut self, b: Bytes) {
        Arm::bytes(self, b);
    }
    fn vla(&mut self, op: super::super::ir::Op, slot: usize) {
        Arm::vla(self, op, slot);
    }
    fn tls(&mut self) {
        Arm::tls(self);
    }
    fn atomic(&mut self, a: A) {
        Arm::atomic(self, a);
    }
    fn trap(&mut self, s: Sys) {
        Arm::trap(self, s);
    }
    fn patch(&mut self, at: usize, dest: usize) -> Result<()> {
        patch(&mut self.e.bytes, at, dest)
    }
    fn label(&mut self) {
        self.pushed = None;
    }
    fn jump(&mut self) -> usize {
        self.hole(0x14000000)
    }
    fn jump_zero(&mut self, x: u32, near: bool) -> usize {
        if near {
            self.hole(0xb4000000 | x)
        } else {
            self.emit(0xb5000040 | x);
            self.jump()
        }
    }
    fn compare_imm(&mut self, b: B, k: K, x: u32, v: i64, near: bool) -> usize {
        let sf = if k.size() == 4 { 0 } else { 1 << 31 };
        if near && v == 0 && matches!(b, B::Eq | B::Ne) {
            return self.hole(if b == B::Eq { 0x35000000 } else { 0x34000000 } | sf | x);
        }
        if v.unsigned_abs() < 4096 {
            let cmp = sf | if v >= 0 { 0x7100001f } else { 0x3100001f };
            self.emit(cmp | (v.unsigned_abs() as u32) << 10 | x << 5);
            self.jump_flags(condition(b, k), near)
        } else {
            let y = self.literal(1, v);
            self.compare(b, k, x, y, near)
        }
    }
    fn compare(&mut self, b: B, k: K, x: u32, y: u32, near: bool) -> usize {
        self.binary(b, k, 0, x, y, true);
        self.jump_flags(condition(b, k), near)
    }
    fn bin(&mut self, b: B, k: K, d: u32, x: u32, y: u32) {
        self.binary(b, k, d, x, y, false);
    }
    fn select(&mut self, b: B, k: K, d: u32, x: u32, y: u32) -> Result<()> {
        self.emit(0xeb00001f | y << 16 | x << 5);
        self.emit(0x9a800000 | y << 16 | condition(b, k) << 12 | x << 5 | d);
        Ok(())
    }
    fn clz(&mut self, d: u32, x: u32) {
        self.emit(0xdac01000 | x << 5 | d);
    }
    fn sqrt(&mut self, d: u32, x: u32) {
        self.code(&[0x9e670000 | x << 5, 0x1e61c000, 0x9e660000 | d]);
    }
}

pub(super) fn function(e: &mut Encoder, f: &Function) -> Result<()> {
    if e.register_params
        && let Some(kind) = f.byte_primitive()
    {
        let mut a = Arm {
            e,
            pushed: None,
            locals: locals::Locals::default(),
        };
        if kind == Bytes::Compare {
            a.compare_short();
        }
        for i in 0..f.params.len() as u32 {
            a.mov(i, Arm::FIRST + i);
        }
        a.bytes(kind);
        a.emit(0xd65f03c0);
        return Ok(());
    }
    // Bit tests, conditional branches and jumps have 14-, 19- and
    // 26-bit signed word displacements respectively. Small functions
    // finish in the first pass. Keep other functions' fixups untouched.
    let (base, calls, globals, imports) = (
        e.bytes.len(),
        e.functions.len(),
        e.globals.len(),
        e.imports.len(),
    );
    let mut range = Reach::Bit;
    loop {
        let result = super::stack::function(
            Arm {
                e,
                pushed: None,
                locals: locals::Locals::default(),
            },
            f,
            range,
        );
        range = match (result.is_err(), e.bytes.len() - base, range) {
            (true, 1_048_576.., Reach::Bit | Reach::Conditional) => Reach::Long,
            (true, 32_768.., Reach::Bit) => Reach::Conditional,
            _ => return result,
        };
        e.bytes.truncate(base);
        e.functions.truncate(calls);
        e.globals.truncate(globals);
        e.imports.truncate(imports);
    }
}

#[cfg(test)]
#[test]
fn logical_masks_round_trip() {
    // Enumerate every distinct element, run length and rotation. Compute
    // the expected encoding directly from these parameters.
    for word in [false, true] {
        let mut count = 0;
        for power in 1..=if word { 5 } else { 6 } {
            let width = 1u32 << power;
            for ones in 1..width {
                let run = (1u64 << ones) - 1;
                let mut base = 0;
                for i in 0..64 / width {
                    base |= run << (i * width);
                }
                for rotate in 0..width {
                    let n = u32::from(width == 64);
                    let s = (!((width << 1) - 1) & 63) | (ones - 1);
                    let expected = (n << 22) | (rotate << 16) | (s << 10);
                    assert_eq!(
                        logical_mask(base.rotate_right(rotate), word),
                        Some(expected)
                    );
                    count += 1;
                }
            }
        }
        assert_eq!(count, if word { 1302 } else { 5334 });
        for x in [0, u64::MAX, 0x1013, 0xa0000005] {
            assert_eq!(logical_mask(x, word), None);
        }
    }
}

#[test]
fn bit_branch_displacements_preserve_the_bit_number() {
    for opcode in [0x3600_0000u32, 0x3700_0000, 0xb600_0000, 0xb700_0000] {
        let original = opcode | 31 << 19 | 14;
        let at = 32772;
        let mut bytes = vec![0u8; at + 4];
        for displacement in [-32772i32, -32768, -4, 0, 4, 32764, 32768] {
            bytes[at..].copy_from_slice(&original.to_le_bytes());
            let result = patch(&mut bytes, at, (at as i32 + displacement) as usize);
            assert_eq!(result.is_ok(), (-32768..32768).contains(&displacement));
            let insn = word(&bytes, at).unwrap();
            assert_eq!(insn & !(0x3fff << 5), original);
            if result.is_ok() {
                assert_eq!(((insn as i32) << 13 >> 18) * 4, displacement);
            }
        }
    }
}
