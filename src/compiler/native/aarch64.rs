//! AArch64 instruction selection for the shared typed IR. The frame pointer
//! addresses the same eight-byte local slots as the VM. Temporaries below
//! the frame use 16-byte stack slots so SP is always suitably aligned.
use super::*;
mod darwin;
mod memory;
mod system;

struct Arm<'a> {
    e: &'a mut Encoder,
    pushed: Option<(usize, u32)>,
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
    fn pos(&self) -> usize {
        self.e.bytes.len()
    }
    fn emit(&mut self, w: u32) {
        self.e.raw(&w.to_le_bytes());
    }
    fn code(&mut self, words: &[u32]) {
        for &w in words {
            self.emit(w);
        }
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
    fn address(&mut self, reg: u32, index: usize, func: bool) {
        let pos = self.pos();
        if func {
            self.e.functions.push((pos, index));
        } else {
            self.e.globals.push((pos, index));
        }
        self.code(&[0x90000000 | reg, 0x91000000 | reg << 5 | reg]);
    }
    fn call(&mut self, target: Option<usize>, n: usize) {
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
    fn normalize(&mut self, k: K, r: u32) {
        let op = match k {
            K::I8 => 0x93401c00,
            K::I16 => 0x93403c00,
            K::I => 0x93407c00,
            K::U8 => 0xd3401c00,
            K::U16 => 0xd3403c00,
            K::U | K::F => 0xd3407c00,
            _ => return,
        };
        self.emit(op | r << 5 | r);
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
    fn float_in(&mut self, k: K, r: u32) {
        self.emit((if k == K::F { 0x1e270000 } else { 0x9e670000 }) | r << 5 | r);
    }
    fn float_out(&mut self, k: K) {
        self.emit(if k == K::F { 0x1e260000 } else { 0x9e660000 });
    }
    fn binary(&mut self, op: B, k: K) {
        use B::*;
        if k.real() {
            self.float_in(k, 0);
            self.float_in(k, 1);
            let prec = u32::from(k == K::D) << 22;
            let word = match op {
                Add => 0x1e212800,
                Sub => 0x1e213800,
                Mul => 0x1e210800,
                Div => 0x1e211800,
                _ => 0x1e212000,
            };
            self.emit(word | prec);
            if !op.comparison() {
                self.float_out(k);
                return;
            }
        } else if !op.comparison() {
            let div = if k.unsigned() { 0x9ac10800 } else { 0x9ac10c00 };
            let word = match op {
                Add => 0x8b010000,
                Sub => 0xcb010000,
                Mul => 0x9b017c00,
                MulHigh => 0x9bc17c00,
                Div => div,
                Rem => {
                    self.emit(div | 2);
                    0x9b018040
                }
                And => 0x8a010000,
                Or => 0xaa010000,
                Xor => 0xca010000,
                Shl => 0x9ac12000,
                Shr if k.unsigned() => 0x9ac12400,
                Shr => 0x9ac12800,
                _ => unreachable!(),
            };
            self.emit(word);
            self.normalize(k, 0);
            return;
        } else {
            self.emit(0xeb01001f);
        }
        // FCMP produces unordered NZCV=0011, so use MI and LS for < and <=.
        let cond = match op {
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
        };
        self.emit(0x9a9f07e0 | ((cond ^ 1) << 12));
    }
    fn prologue(&mut self, f: &Function) -> usize {
        self.code(&[0xa9bf7bfd, 0x910003fd]); // save FP and LR
        let va = f.variadic || f.ops.iter().any(|op| matches!(op, Va));
        let size = (f.frame + 8 * usize::from(va)).next_multiple_of(16);
        self.add(31, 31, -(size as i64));
        if va {
            self.emit(0x8b0f13a9); // x9 = FP + 16*argc
        }
        for i in 0..f.params {
            if va {
                self.mem(true, K::UL, 0, 9, -((i * 16) as i64));
            } else {
                self.mem(
                    true,
                    K::UL,
                    0,
                    29,
                    ((f.params + usize::from(f.returns_record) - i) * 16) as i64,
                );
            }
            self.mem(false, K::UL, 0, 29, -(((i + 1) * 8) as i64));
        }
        if va {
            // Compact just the unnamed arguments into consecutive 8-byte
            // values, low addresses first. A hidden result pointer is last.
            self.add(9, 29, 16 + 16 * i64::from(f.returns_record));
            self.mov(10, 9);
            self.add(11, 15, -(f.params as i64 + i64::from(f.returns_record)));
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
        self.code(&[0x910003bf, 0xa8c17bfd, 0xd65f03c0]);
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
    let mut a = Arm { e, pushed: None };
    // Linux initial stack: argc, argv[], NULL, envp[]. x19 is the TLS token.
    a.imm(19, 16);
    if a.e.target.is_macos() {
        // dyld calls the LC_MAIN entry point with argc, argv, envp.
        a.mov(20, 0);
        a.mov(21, 1);
        a.mov(22, 2);
        a.imm(23, 0);
    } else {
        a.code(&[0xf94003f4, 0x910023f5, 0x8b140eb6, 0x910022d6]);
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
    if a.e.target.is_macos() {
        a.import("_exit");
    } else {
        a.syscall(94);
    }
    Ok(())
}
pub(super) fn function(e: &mut Encoder, f: &Function) -> Result<()> {
    let mut a = Arm { e, pushed: None };
    let size = a.prologue(f);
    let mut labels = vec![0; f.labels];
    let mut branches = Vec::new();
    for &op in &f.ops {
        match op {
            Kst(x) => {
                a.imm(0, x);
                a.push(0);
            }
            Addr(n) => {
                a.add(0, 29, -(n as i64));
                a.push(0);
            }
            Global(off) | Func(off) => {
                a.address(0, off, matches!(op, Func(_)));
                a.push(0);
            }
            Local(slot, k) => {
                a.mem(true, k, 0, 29, -(slot as i64));
                a.push(0);
            }
            Load(k) => {
                a.pop(0);
                a.mem(true, k, 0, 0, 0);
                a.push(0);
            }
            Store(k) => {
                a.pop(0);
                a.pop(1);
                a.mem(false, k, 0, 1, 0);
                a.normalize(k, 0);
                a.push(0);
            }
            Pair(k, slot) => {
                a.pop(2);
                a.pop(1);
                a.add(0, 29, -(slot as i64));
                a.mem(false, k, 1, 0, 0);
                a.mem(false, k, 2, 0, k.size() as i64);
                a.push(0);
            }
            Offset(n) => {
                a.pop(0);
                a.add(0, 0, n);
                a.push(0);
            }
            Dup => {
                a.mem(true, K::UL, 0, 31, 0);
                a.push(0);
            }
            Pop => a.pop(31),
            Swap => {
                a.pop(0);
                a.pop(1);
                a.push(0);
                a.push(1);
            }
            Rot => {
                a.pop(2);
                a.pop(1);
                a.pop(0);
                a.push(1);
                a.push(2);
                a.push(0);
            }
            Cast(from, to) => {
                a.pop(0);
                a.cast(from, to);
                a.push(0);
            }
            LeadingZeros => {
                a.pop(0);
                a.emit(0xdac01000);
                a.push(0);
            }
            SquareRoot => {
                a.pop(0);
                a.code(&[0x9e670000, 0x1e61c000, 0x9e660000]);
                a.push(0);
            }
            Bin(b, k) => {
                a.pop(1);
                a.pop(0);
                a.binary(b, k);
                a.push(0);
            }
            Immediate(b, k, n) => {
                a.pop(0);
                a.imm(1, n as i64);
                a.binary(b, k);
                a.push(0);
            }
            Update(slot, k, n) => {
                a.mem(true, k, 0, 29, -(slot as i64));
                a.add(0, 0, n as i64);
                a.mem(false, k, 0, 29, -(slot as i64));
            }
            Label(l) => {
                labels[l] = a.pos();
                a.pushed = None;
            }
            Jump(l) | Jz(l) => {
                if matches!(op, Jz(_)) {
                    a.pop(0);
                    a.emit(0xb5000040);
                }
                branches.push((a.hole(0x14000000), l));
            }
            Direct(id, n) => {
                a.call(Some(id), n as usize);
                a.push(0);
            }
            Call(n) => {
                a.call(None, n as usize);
                a.push(0);
            }
            Va => {
                a.mem(true, K::UL, 0, 29, -(size as i64));
                a.push(0);
            }
            Ret => {
                a.pop(0);
                a.ret();
            }
            RetCopy(n) | Copy(n) => {
                a.pop(1);
                let ret = matches!(op, RetCopy(_));
                if ret {
                    a.mem(true, K::UL, 0, 29, 16);
                } else {
                    a.pop(0);
                }
                a.imm(2, n as i64);
                a.move_bytes(false);
                if ret {
                    a.ret();
                } else {
                    a.push(0);
                }
            }
            Clear(n) => {
                a.pop(0);
                a.imm(1, 0);
                a.imm(2, n as i64);
                a.move_bytes(true);
            }
            StackAlloc(slot) | StackFree(slot) | ZeroVla(slot) => a.vla(op, slot),
            Memory(b) => a.bytes(b),
            ThreadLocal(n) => a.tls(n),
            Atomic(action) => a.atomic(action),
            Trap(s) => {
                a.trap(s);
                a.push(0);
            }
        }
    }
    for (at, l) in branches {
        patch(&mut a.e.bytes, at, labels[l])?;
    }
    Ok(())
}
