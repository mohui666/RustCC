//! Shrink branches after laying out a function. Only branches between
//! IR labels can cross an instruction that changes size. Intra-instruction
//! jumps (casts and loop kernels) retain their original relative offsets.
use super::*;

impl Encoder {
    pub(super) fn patch_branches(
        &mut self,
        branches: &[(usize, usize)],
        labels: &mut [usize],
        tables: &mut [(usize, usize)],
    ) {
        // Locations in this table are the ends of the original encodings.
        let mut cuts = Vec::new();
        let mut saved = 0;
        for &(field, label) in branches {
            let short_start = field - if self.bytes[field - 1] == 0xe9 { 1 } else { 2 };
            let target = labels[label];
            let distance = if target >= field + 4 {
                target as isize - (field + 4) as isize
            } else {
                target as isize - (short_start + 2) as isize
            };
            if i8::try_from(distance).is_ok() {
                saved += field + 4 - short_start - 2;
                cuts.push((field + 4, saved));
            }
        }
        if cuts.is_empty() {
            for &(field, label) in branches {
                self.patch(field, labels[label]);
            }
            return;
        }
        let adjust = |pos: usize| {
            let n = cuts.partition_point(|&(end, _)| end <= pos);
            if n == 0 { pos } else { pos - cuts[n - 1].1 }
        };
        for refs in [&mut self.functions, &mut self.globals] {
            for (pos, _) in refs.iter_mut().rev() {
                if *pos < cuts[0].0 {
                    break;
                }
                *pos = adjust(*pos);
            }
        }
        for (pos, _) in self.imports.iter_mut().rev() {
            if *pos < cuts[0].0 {
                break;
            }
            *pos = adjust(*pos);
        }
        let mut from = 0;
        let mut delta = 0;
        let mut next = 0;
        for &(field, label) in branches {
            let opcode = self.bytes[field - 1];
            let start = field - if opcode == 0xe9 { 1 } else { 2 };
            let target = adjust(labels[label]);
            let to = start - delta;
            if delta != 0 {
                self.bytes.copy_within(from..start, from - delta);
            }
            if cuts.get(next).is_some_and(|c| c.0 == field + 4) {
                self.bytes[to] = if opcode == 0xe9 { 0xeb } else { opcode - 0x10 };
                let disp = target as isize - (to + 2) as isize;
                debug_assert!(i8::try_from(disp).is_ok());
                self.bytes[to + 1] = disp as u8;
                delta = cuts[next].1;
                next += 1;
            } else {
                self.bytes.copy_within(start..field, to);
                self.patch(field - delta, target);
            }
            from = field + 4;
        }
        self.bytes.copy_within(from.., from - delta);
        self.bytes.truncate(self.bytes.len() - delta);
        if !tables.is_empty() {
            for pos in labels {
                *pos = adjust(*pos);
            }
            for (pos, _) in tables {
                *pos = adjust(*pos);
            }
        }
    }
}

use crate::compiler::ir::Op;

// x86 condition codes for a true comparison. Inverting bit zero branches
// on the false result, matching Jz. The floating-point path also needs
// unordered handling and stays in the general encoder.
pub(super) fn condition(op: B, unsigned: bool) -> Option<u8> {
    Some(match op {
        B::Eq => 0x84,
        B::Ne => 0x85,
        B::Lt if unsigned => 0x82,
        B::Le if unsigned => 0x86,
        B::Gt if unsigned => 0x87,
        B::Ge if unsigned => 0x83,
        B::Lt => 0x8c,
        B::Le => 0x8e,
        B::Gt => 0x8f,
        B::Ge => 0x8d,
        _ => return None,
    })
}
pub(super) fn target(ops: &[Op], cc: u8) -> Option<(usize, usize, u8)> {
    match *ops {
        [Jz(label), ..] => Some((1, label, cc ^ 1)),
        [Kst(0), Bin(B::Eq, K::UL), Jz(label), ..] => Some((3, label, cc)),
        [Kst(0), Bin(B::Ne, K::UL), Jz(label), ..] => Some((3, label, cc ^ 1)),
        _ => None,
    }
}
impl Encoder {
    pub(super) fn width_prefix(&mut self, k: K) {
        match k.size() {
            2 => self.raw(&[0x66]),
            8 => self.raw(&[0x48]),
            _ => {}
        }
    }
    pub(super) fn frame_operand(&mut self, slot: usize, field: u8) {
        let at = self.bytes.len();
        self.frame_offset(slot);
        self.bytes[at] |= field << 3;
    }
    fn cmp_imm(&mut self, slot: usize, k: K, x: i64) {
        self.width_prefix(k);
        let short = k.size() == 1 || k.normalize(x as i8 as i64) == x;
        self.raw(&[if k.size() == 1 {
            0x80
        } else if short {
            0x83
        } else {
            0x81
        }]);
        self.frame_operand(slot, 7);
        self.raw(&x.to_le_bytes()[..if short { 1 } else { k.size().min(4) }]);
    }
    pub(super) fn compare_jump(
        &mut self,
        ops: &[Op],
        branches: &mut Vec<(usize, usize)>,
    ) -> Option<usize> {
        // These forms read the backing frame directly.
        if matches!(ops.first(),Some(Local(s,_)) if self.homes.get(*s).is_some())
            || matches!(ops.get(1),Some(Local(s,_)) if self.homes.get(*s).is_some())
        {
            return None;
        }
        let (n, label, cc) = match *ops {
            [Local(slot, k), Kst(x), Bin(b, t), ref rest @ ..]
                if !k.real()
                    && !t.real()
                    && (k == t || x == 0 && matches!(b, B::Eq | B::Ne))
                    && k.normalize(x) == x
                    && (k.size() != 8 || i32::try_from(x).is_ok()) =>
            {
                let (n, label, cc) = target(rest, condition(b, t.unsigned())?)?;
                self.cmp_imm(slot, k, x);
                (n + 3, label, cc)
            }
            [Local(left, k), Local(right, s), Bin(b, t), ref rest @ ..]
                if !k.real() && k == s && s == t =>
            {
                let (n, label, cc) = target(rest, condition(b, t.unsigned())?)?;
                self.load(k, Some(left));
                self.width_prefix(k);
                self.raw(&[if k.size() == 1 { 0x3a } else { 0x3b }]);
                self.frame_offset(right);
                (n + 3, label, cc)
            }
            [Local(slot, k), Jz(label), ..] if !k.real() => {
                self.cmp_imm(slot, k, 0);
                (2, label, 0x84)
            }
            [Kst(0), Bin(b, k), ref rest @ ..] if !k.real() && matches!(b, B::Eq | B::Ne) => {
                let (n, label, cc) = target(rest, condition(b, k.unsigned())?)?;
                self.raw(&[0x58, 0x48, 0x85, 0xc0]);
                (n + 2, label, cc)
            }
            [Bin(b, k), ref rest @ ..] if !k.real() => {
                let (n, label, cc) = target(rest, condition(b, k.unsigned())?)?;
                self.raw(&[0x59, 0x58, 0x48, 0x39, 0xc8]);
                (n + 1, label, cc)
            }
            _ => return None,
        };
        self.raw(&[0x0f, cc]);
        branches.push((self.hole(), label));
        Some(n)
    }
    pub(super) fn constant_store(&mut self, ops: &[Op]) -> bool {
        let [Addr(slot), Kst(x), Store(k), Pop, ..] = *ops else {
            return false;
        };
        if self.homes.get(slot).is_some() || k.size() == 8 && i32::try_from(x).is_err() {
            return false;
        }
        self.width_prefix(k);
        self.raw(&[if k.size() == 1 { 0xc6 } else { 0xc7 }]);
        self.frame_offset(slot);
        self.raw(&x.to_le_bytes()[..k.size().min(4)]);
        true
    }

    // An address below a self-contained RHS is used only by its final
    // discarded store. Fold the address into the store's ModR/M byte.
    pub(super) fn local_destination(rhs: &[Op]) -> Option<(usize, K)> {
        let mut depth = 0usize;
        for (i, &op) in rhs.iter().take(40).enumerate() {
            match op {
                Addr(_) | Global(_) | Func(_) | Kst(_) | Local(..) => depth += 1,
                Offset(_) | Load(_) | Cast(..) | Immediate(..) | LeadingZeros if depth != 0 => {}
                Bin(..) if depth >= 2 => depth -= 1,
                Direct(_, n, _) if depth >= n as usize => depth = depth + 1 - n as usize,
                Store(k) if depth == 1 && matches!(rhs.get(i + 1), Some(Pop)) => {
                    return Some((i, k));
                }
                _ => return None,
            }
        }
        None
    }
    pub(super) fn store_to(&mut self, address: Op, k: K, top: bool) {
        if top {
            self.bytes.pop();
        } else {
            self.raw(&[0x58]);
        }
        if let Addr(slot) = address
            && let Some(r) = self.homes.get(slot)
        {
            self.set_home(r, k);
            return;
        }
        self.width_prefix(k);
        self.raw(&[if k.size() == 1 { 0x88 } else { 0x89 }]);
        match address {
            Addr(slot) => self.frame_offset(slot),
            Global(base) => self.rip_operand(base),
            _ => unreachable!(),
        }
    }
}

impl Encoder {
    // A register already extends every loaded integer to a full word.
    // Reuse it through promotions and unsigned 64-bit conversions.
    pub(super) fn trivial_cast(a: K, b: K) -> bool {
        !a.real()
            && !b.real()
            && (b.size() == 8 || a == b || a.size() < b.size() && (a.unsigned() || !b.unsigned()))
    }

    pub(super) fn displaced_load(&mut self, ops: &[Op], cached: bool) -> bool {
        let [offset, Load(k), ..] = *ops else {
            return false;
        };
        let d = match offset {
            Immediate(B::Add, K::L | K::UL, x) => x,
            Immediate(B::Sub, K::L | K::UL, x) if x != i32::MIN => -x,
            Offset(x) if i32::try_from(x).is_ok() => x as i32,
            _ => return false,
        };
        if cached {
            self.bytes.pop();
        } else {
            self.raw(&[0x58]);
        }
        self.load_opcode(k);
        if let Ok(v) = i8::try_from(d) {
            self.raw(&[0x40, v as u8]);
        } else {
            self.raw(&[0x80]);
            self.int(d);
        }
        self.raw(&[0x50]);
        true
    }
    pub(super) fn update(&mut self, slot: usize, k: K, delta: i32) {
        if let Some(r) = self.homes.get(slot) {
            self.update_home(r, k, delta);
            return;
        }
        self.width_prefix(k);
        if matches!(delta, 1 | -1) {
            self.raw(&[if k.size() == 1 { 0xfe } else { 0xff }]);
            self.frame_operand(slot, u8::from(delta < 0));
            return;
        }
        let short = i8::try_from(delta).is_ok();
        self.raw(&[if k.size() == 1 {
            0x80
        } else if short {
            0x83
        } else {
            0x81
        }]);
        self.frame_offset(slot);
        self.raw(&delta.to_le_bytes()[..if short { 1 } else { k.size().min(4) }]);
    }

    // Select an x86 memory or immediate operand directly on the RHS of a
    // binary operation. No instruction here may move a memory access across
    // another operation. On success the result is either in RAX or consumed
    // by a conditional branch.
    pub(super) fn binary_operand(
        &mut self,
        ops: &[Op],
        cached: bool,
        branches: &mut Vec<(usize, usize)>,
    ) -> Option<(usize, bool)> {
        let [rhs, Bin(b, t), ref rest @ ..] = *ops else {
            return None;
        };
        if t.real() || t.size() < 4 {
            return None;
        }
        let cmp = condition(b, t.unsigned());
        let which = match b {
            B::Add => 0,
            B::Or => 1,
            B::And => 4,
            B::Sub => 5,
            B::Xor => 6,
            B::Mul if matches!(rhs, Local(..)) => 0,
            _ if cmp.is_some() => 7,
            _ => return None,
        };
        match rhs {
            Local(slot, s)
                if self.homes.get(slot).is_none() && s.size() >= t.size() && !s.real() => {}
            Kst(x) if t.size() == 4 || i32::try_from(x).is_ok() => {}
            _ => return None,
        }
        if cached {
            self.bytes.pop();
        } else {
            self.raw(&[0x58]);
        }
        self.width_prefix(t);
        match rhs {
            Local(slot, _) => {
                if b == B::Mul {
                    self.raw(&[0x0f, 0xaf]);
                } else {
                    self.raw(&[3 | (which << 3)]);
                }
                self.frame_offset(slot);
            }
            Kst(0) if cmp.is_some() => self.raw(&[0x85, 0xc0]),
            Kst(x) if i8::try_from(x as i32).is_ok() => {
                self.raw(&[0x83, 0xc0 | (which << 3), x as u8])
            }
            Kst(x) => {
                self.raw(&[5 | (which << 3)]);
                self.int(x as i32);
            }
            _ => unreachable!(),
        }
        if let Some(cc) = cmp {
            if let Some((n, label, cc)) = target(rest, cc) {
                self.raw(&[0x0f, cc]);
                branches.push((self.hole(), label));
                return Some((2 + n, false));
            }
            self.raw(&[0x0f, cc + 0x10, 0xc0, 0x0f, 0xb6, 0xc0]);
        } else if t == K::I {
            self.normalize(t);
        }
        self.raw(&[0x50]);
        Some((2, true))
    }
}
