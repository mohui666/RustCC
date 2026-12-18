//! Register allocation for small counted loops. A loop must have one entry,
//! a single back edge and no calls, escaping local addresses or volatile
//! accesses. Frame slots are loaded at entry and written back at exit.
//! Ineligible code falls through to the ordinary stack encoder.
use super::*;
use crate::compiler::ir::Op;

// The private ABI reserves RBX for the thread token and R12..R15 for process arguments
// and SIMD capabilities. There are no calls
// inside these regions. Temporary registers are indexed by expression depth.
const VARS: [u8; 4] = [8, 9, 10, 11];
const TEMPS: [u8; 5] = [0, 1, 2, 6, 7];
#[derive(Clone, Copy, PartialEq)]
enum Value {
    Address(usize),
    Pointer,
    Scalar,
    Wide,
}
#[derive(Default)]
struct Slots {
    offsets: Vec<usize>,
    written: Vec<bool>,
}
impl Slots {
    fn add(&mut self, slot: usize, write: bool) -> Option<()> {
        if let Some(i) = self.offsets.iter().position(|&s| s == slot) {
            self.written[i] |= write;
        } else if self.offsets.len() < VARS.len() {
            self.offsets.push(slot);
            self.written.push(write);
        } else {
            return None;
        }
        Some(())
    }
    fn reg(&self, n: usize) -> Option<u8> {
        self.offsets.iter().position(|&s| s == n).map(|i| VARS[i])
    }
}
impl Encoder {
    pub(super) fn counted_loop(&mut self, ops: &[Op]) -> Option<usize> {
        let [
            Label(test),
            Local(index, kind @ (K::U | K::I)),
            Kst(bound),
            Bin(B::Lt, k),
            Jz(exit),
            Jump(body),
            Label(step),
            Update(inc, t, 1),
            Jump(head),
            Label(entry),
            rest @ ..,
        ] = ops
        else {
            return None;
        };
        if k != kind || t != kind || test != head || body != entry || inc != index {
            return None;
        }
        let bound = if *kind == K::U {
            u32::try_from(*bound).ok()? as i32
        } else {
            i32::try_from(*bound).ok()?
        };
        let end = rest
            .iter()
            .take(128)
            .position(|op| matches!(op,Label(l) if l==exit))?;
        let [code @ .., Jump(next)] = &rest[..end] else {
            return None;
        };
        if next != step || code.is_empty() {
            return None;
        }
        if *kind == K::U && self.vector_update(code, *index, bound).is_some() {
            return Some(10 + end + 1);
        }
        let mut slots = Slots::default();
        slots.add(*index, true)?;
        for op in code {
            match *op {
                Local(n, K::I | K::U) => slots.add(n, false)?,
                Addr(n) if n != *index => slots.add(n, true)?,
                Local(..) | Addr(_) | Call(_) | Direct(..) | Trap(_) | Ret | RetCopy(_)
                | Update(..) => return None,
                _ => {}
            }
        }
        // Keep relocation and machine-code output transactional when an
        // unsupported operator or a stack spill is encountered.
        let mark = self.bytes.len();
        let refs = self.globals.len();
        if self
            .emit_counted(code, &slots, bound, *kind == K::U)
            .is_none()
        {
            self.bytes.truncate(mark);
            self.globals.truncate(refs);
            return None;
        }
        Some(10 + end + 1)
    }
    fn emit_counted(
        &mut self,
        code: &[Op],
        slots: &Slots,
        bound: i32,
        unsigned: bool,
    ) -> Option<()> {
        for (i, &n) in slots.offsets.iter().enumerate() {
            self.var_frame(VARS[i], n, false);
        }
        let compare = |e: &mut Self| {
            e.raw(&[0x41, 0x81, 0xf8]);
            e.int(bound);
        };
        compare(self);
        self.raw(&[0x0f, if unsigned { 0x83 } else { 0x8d }]);
        let done = self.hole();
        // Keep one loop-invariant array base in RDI. The induction register
        // and the x86 addressing scale then replace a multiply and add.
        let base = code.windows(4).find_map(|ops| match ops {
            [
                Global(g),
                Local(_, K::U),
                Immediate(B::Mul, K::L, 1 | 2 | 4 | 8),
                Bin(B::Add, K::UL),
            ] => Some(*g),
            _ => None,
        });
        if let Some(off) = base {
            self.raw(&[0x48, 0x8d, 0x3d]);
            let at = self.hole();
            self.globals.push((at, off));
        }
        let start = self.bytes.len();
        let mut stack = Vec::<Value>::new();
        let mut i = 0;
        while i < code.len() {
            let op = code[i];
            let depth = stack.len();
            i += 1;
            let reg = |d: usize| TEMPS.get(d).copied().filter(|&r| r != 7 || base.is_none());
            if let [
                Global(g),
                Local(n, K::U),
                Immediate(B::Mul, K::L, scale @ (1 | 2 | 4 | 8)),
                Bin(B::Add, K::UL),
                next @ ..,
            ] = &code[i - 1..]
                && Some(*g) == base
            {
                let sib = (((*scale as u8).trailing_zeros() as u8) << 6)
                    | ((slots.reg(*n)? & 7) << 3)
                    | 7;
                if let [Load(K::U | K::I), Store(K::U | K::I), Pop, ..] = next
                    && let [Value::Address(slot)] = stack.as_slice()
                {
                    self.raw(&[0x46, 0x8b, 4 | ((slots.reg(*slot)? & 7) << 3), sib]);
                    stack.clear();
                    i += 6;
                    continue;
                }
                if let [Local(src, K::U | K::I), Store(K::U | K::I), Pop, ..] = next
                    && depth == 0
                {
                    self.raw(&[0x46, 0x89, 4 | ((slots.reg(*src)? & 7) << 3), sib]);
                    i += 6;
                    continue;
                }
                let dst = 4 | (reg(depth)? << 3);
                if matches!(next.first(), Some(Load(K::U | K::I))) {
                    self.raw(&[0x42, 0x8b, dst, sib]);
                    stack.push(Value::Scalar);
                    i += 4;
                } else {
                    self.raw(&[0x4a, 0x8d, dst, sib]);
                    stack.push(Value::Pointer);
                    i += 3;
                }
                continue;
            }
            if depth == 0
                && let [
                    Local(lhs, K::I | K::U),
                    Kst(v),
                    Bin(cmp, k @ (K::I | K::U)),
                    tail @ ..,
                ] = &code[i - 1..]
                && cmp.comparison()
                && (*v >= i32::MIN as i64 && *v <= u32::MAX as i64)
            {
                i += 2 + self.conditional_assign(
                    tail,
                    slots,
                    *cmp,
                    k.unsigned(),
                    Some((slots.reg(*lhs)?, *v as i32)),
                )?;
                continue;
            }
            match op {
                Addr(n) if depth == 0 => stack.push(Value::Address(n)),
                Local(n, K::I | K::U) => {
                    self.reg_rr(0x89, reg(depth)?, slots.reg(n)?, false);
                    stack.push(Value::Scalar);
                }
                Global(off) => {
                    let dst = reg(depth)?;
                    self.raw(&[0x48, 0x8d, 0x05 | (dst << 3)]);
                    let at = self.hole();
                    self.globals.push((at, off));
                    stack.push(Value::Pointer);
                }
                Kst(n) if n >= i32::MIN as i64 && n <= u32::MAX as i64 => {
                    self.raw(&[0xb8 + reg(depth)?]);
                    self.int(n as i32);
                    stack.push(Value::Scalar);
                }
                Dup => {
                    let v = *stack.last()?;
                    if !matches!(v, Value::Address(_)) {
                        self.reg_rr(0x89, reg(depth)?, reg(depth - 1)?, v != Value::Scalar);
                    }
                    stack.push(v);
                }
                Load(K::U | K::I) => {
                    let dst = reg(depth.checked_sub(1)?)?;
                    match stack.pop()? {
                        Value::Address(n) => self.reg_rr(0x89, dst, slots.reg(n)?, false),
                        Value::Pointer => self.raw(&[0x8b, dst * 9]),
                        _ => return None,
                    }
                    stack.push(Value::Scalar);
                }
                Store(K::U | K::I) if depth == 2 && matches!(code.get(i), Some(Pop)) => {
                    if stack.pop()? != Value::Scalar {
                        return None;
                    }
                    match stack.pop()? {
                        Value::Address(n) => self.reg_rr(0x89, slots.reg(n)?, reg(1)?, false),
                        Value::Pointer => self.raw(&[0x89, 0x08]),
                        _ => return None,
                    }
                    i += 1;
                }
                Cast(K::I | K::U, K::I | K::U) if stack.last() == Some(&Value::Scalar) => {}
                Immediate(op, k, n) if stack.last() == Some(&Value::Scalar) => {
                    let dst = reg(depth - 1)?;
                    match k {
                        K::I | K::U => self.reg_imm(dst, op, n, k.unsigned())?,
                        K::L if op == B::Mul => {
                            // Signed subscripts must be extended before scaling.
                            // A preceding unsigned value has a zero high half.
                            if matches!(
                                i.checked_sub(2).and_then(|p| code.get(p)),
                                Some(
                                    Local(_, K::I)
                                        | Bin(_, K::I)
                                        | Cast(_, K::I)
                                        | Immediate(_, K::I, _)
                                        | Load(K::I)
                                        | Kst(..=-1)
                                )
                            ) {
                                self.raw(&[0x48, 0x63, 0xc0 + dst * 9]);
                            }
                            self.raw(&[0x48, 0x69, 0xc0 + dst * 9]);
                            self.int(n);
                            *stack.last_mut()? = Value::Wide;
                        }
                        _ => return None,
                    }
                }
                Bin(B::Add, K::UL) => {
                    if stack.pop()? != Value::Wide || stack.last() != Some(&Value::Pointer) {
                        return None;
                    }
                    self.reg_rr(0x01, reg(depth - 2)?, reg(depth - 1)?, true);
                }
                Bin(b, k @ (K::I | K::U)) => {
                    if stack.pop()? != Value::Scalar || stack.last() != Some(&Value::Scalar) {
                        return None;
                    }
                    let (dst, src) = (reg(depth - 2)?, reg(depth - 1)?);
                    if b.comparison() {
                        if depth != 2 {
                            return None;
                        }
                        i += self.conditional_assign(&code[i..], slots, b, k.unsigned(), None)?;
                        stack.clear();
                    } else {
                        self.reg_bin(dst, src, b)?;
                    }
                }
                _ => return None,
            }
        }
        if !stack.is_empty() {
            return None;
        }
        self.raw(&[0x41, 0xff, 0xc0]);
        compare(self);
        self.raw(&[0x0f, if unsigned { 0x82 } else { 0x8c }]);
        let repeat = self.hole();
        self.patch(repeat, start);
        self.here(done);
        for (i, &n) in slots.offsets.iter().enumerate() {
            if slots.written[i] {
                self.var_frame(VARS[i], n, true);
            }
        }
        Some(())
    }
    // If both arms update the same scalar from the same two locals, a
    // conditional move avoids a data-dependent jump. Delay the comparison
    // until both results are ready to avoid saving condition flags.
    fn conditional_assign(
        &mut self,
        ops: &[Op],
        slots: &Slots,
        cmp: B,
        unsigned: bool,
        literal: Option<(u8, i32)>,
    ) -> Option<usize> {
        let [
            Jz(other),
            Addr(dst),
            Dup,
            Load(a),
            Local(rhs, b),
            Bin(yes, c),
            Store(d),
            Pop,
            Jump(end),
            Label(alt),
            Addr(out),
            Dup,
            Load(e),
            Local(right, f),
            Bin(no, g),
            Store(h),
            Pop,
            Label(done),
            ..,
        ] = ops
        else {
            return None;
        };
        if other != alt
            || end != done
            || out != dst
            || rhs != right
            || ![a, b, c, d, e, f, g, h]
                .iter()
                .all(|k| matches!(k, K::U | K::I))
        {
            return None;
        }
        let mut cc = match cmp {
            B::Eq => 0x94,
            B::Ne => 0x95,
            B::Lt if unsigned => 0x92,
            B::Gt if unsigned => 0x97,
            B::Le if unsigned => 0x96,
            B::Ge if unsigned => 0x93,
            B::Lt => 0x9c,
            B::Le => 0x9e,
            B::Gt => 0x9f,
            B::Ge => 0x9d,
            _ => return None,
        };
        let (dest, src) = (slots.reg(*dst)?, slots.reg(*rhs)?);
        if literal.is_some_and(|(r, _)| r == dest) {
            self.reg_rr(0x89, 0, dest, false);
        }
        if *yes == B::Add {
            // LEA evaluates the sum without clobbering its first input.
            self.raw(&[0x43, 0x8d, 0x14, ((src & 7) << 3) | (dest & 7)]);
        } else {
            self.reg_rr(0x89, 2, dest, false);
            self.reg_bin(2, src, *yes)?;
        }
        self.reg_bin(dest, src, *no)?;
        if let Some((r, n)) = literal {
            let r = if r == dest { 0 } else { r };
            let sign = match (unsigned, cmp, n) {
                (true, B::Lt, i32::MIN)
                | (true, B::Le, i32::MAX)
                | (false, B::Ge, 0)
                | (false, B::Gt, -1) => Some(0x99),
                (true, B::Ge, i32::MIN)
                | (true, B::Gt, i32::MAX)
                | (false, B::Lt, 0)
                | (false, B::Le, -1) => Some(0x98),
                _ => None,
            };
            if let Some(code) = sign {
                cc = code;
                self.reg_rr(0x85, r, r, false);
            } else if n == 0 {
                self.reg_rr(0x85, r, r, false);
            } else {
                if r >= 8 {
                    self.raw(&[0x41]);
                }
                if let Ok(byte) = i8::try_from(n) {
                    self.raw(&[0x83, 0xf8 | (r & 7), byte as u8]);
                } else {
                    self.raw(&[0x81, 0xf8 | (r & 7)]);
                    self.int(n);
                }
            }
        } else {
            self.raw(&[0x39, 0xc8]);
        }
        self.raw(&[0x44, 0x0f, cc - 0x50, 0xc2 | ((dest & 7) << 3)]);
        Some(18)
    }
    fn var_frame(&mut self, reg: u8, slot: usize, store: bool) {
        self.raw(&[0x44, if store { 0x89 } else { 0x8b }]);
        let at = self.bytes.len();
        self.frame_offset(slot);
        self.bytes[at] |= (reg & 7) << 3;
    }
    fn reg_rr(&mut self, op: u8, dst: u8, src: u8, wide: bool) {
        let rex = 0x40 | (u8::from(wide) << 3) | ((src >> 3) << 2) | (dst >> 3);
        if rex != 0x40 {
            self.raw(&[rex]);
        }
        self.raw(&[op, 0xc0 | ((src & 7) << 3) | (dst & 7)]);
    }
    fn reg_bin(&mut self, dst: u8, src: u8, b: B) -> Option<()> {
        let opcode = match b {
            B::Add => 0x01,
            B::Sub => 0x29,
            B::Or => 0x09,
            B::Xor => 0x31,
            B::And => 0x21,
            B::Mul if dst < 8 && src < 8 => {
                self.raw(&[0x0f, 0xaf, 0xc0 | (dst << 3) | src]);
                return Some(());
            }
            _ => return None,
        };
        self.reg_rr(opcode, dst, src, false);
        Some(())
    }
    fn reg_imm(&mut self, dst: u8, b: B, n: i32, unsigned: bool) -> Option<()> {
        let which = match b {
            B::Add => 0,
            B::Sub => 5,
            B::Or => 1,
            B::Xor => 6,
            B::And => 4,
            B::Mul => {
                self.raw(&[0x69, 0xc0 + dst * 9]);
                self.int(n);
                return Some(());
            }
            B::Shl | B::Shr => {
                self.raw(&[
                    0xc1,
                    (if b == B::Shl {
                        0xe0
                    } else if unsigned {
                        0xe8
                    } else {
                        0xf8
                    }) | dst,
                    n as u8,
                ]);
                return Some(());
            }
            _ => return None,
        };
        self.raw(&[0x81, 0xc0 | (which << 3) | dst]);
        self.int(n);
        Some(())
    }
}
