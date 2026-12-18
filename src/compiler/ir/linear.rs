//! Fold loops made of unsigned shifts and XORs. For a fixed shift the
//! operation distributes over XOR. Store one output column per input bit
//! and compose the transforms by repeated squaring. A fixed-size loop in
//! the existing IR then combines just the columns selected by the input.
//! The transform is only profitable on large, statically bounded loops.
use super::*;
use Op::*;

struct Transform {
    columns: Vec<u64>,
    bias: u64,
}
impl Transform {
    fn identity(bits: usize) -> Self {
        Self {
            columns: (0..bits).map(|i| 1 << i).collect(),
            bias: 0,
        }
    }
    fn apply(&self, mut v: u64) -> u64 {
        let mut out = 0;
        while v != 0 {
            out ^= self.columns[v.trailing_zeros() as usize];
            v &= v - 1;
        }
        out
    }
    fn compose(&self, rhs: &Self) -> Self {
        Self {
            columns: rhs.columns.iter().map(|&v| self.apply(v)).collect(),
            bias: self.apply(rhs.bias) ^ self.bias,
        }
    }
    fn repeat(mut self, mut count: u64) -> Self {
        let mut acc = Self::identity(self.columns.len());
        while count != 0 {
            if count & 1 != 0 {
                acc = self.compose(&acc);
            }
            count >>= 1;
            if count != 0 {
                self = self.compose(&self);
            }
        }
        acc
    }
    fn parse(mut code: &[Op], dst: usize, k: K, step: usize, exit: usize) -> Option<(Self, usize)> {
        let bits = k.size() * 8;
        let mask = u64::MAX >> (64 - bits);
        let mut tr = Self::identity(bits);
        let len = code.len();
        loop {
            let tail = match code {
                [Addr(d), Dup, Load(t), rest @ ..] if *d == dst && *t == k => rest,
                [Addr(d), Local(src, t), rest @ ..] if *d == dst && src == d && *t == k => rest,
                _ => break,
            };
            match tail {
                [
                    Local(s, a),
                    Immediate(shift @ (B::Shl | B::Shr), b, n),
                    Bin(B::Xor, c),
                    Store(d),
                    Pop,
                    rest @ ..,
                ] if *s == dst
                    && [a, b, c, d].iter().all(|&&t| t == k)
                    && (0..bits as i32).contains(n) =>
                {
                    for x in tr.columns.iter_mut().chain(core::iter::once(&mut tr.bias)) {
                        *x ^= if *shift == B::Shl {
                            (*x << n) & mask
                        } else {
                            *x >> n
                        };
                    }
                    code = rest;
                }
                [
                    Immediate(op @ (B::And | B::Or | B::Xor), a, x),
                    Store(b),
                    Pop,
                    rest @ ..,
                ] if *a == k && *b == k => {
                    let m = *x as u64 & mask;
                    match op {
                        B::And => {
                            for v in &mut tr.columns {
                                *v &= m
                            }
                            tr.bias &= m;
                        }
                        B::Or => {
                            for v in &mut tr.columns {
                                *v &= !m
                            }
                            tr.bias |= m;
                        }
                        _ => tr.bias ^= m,
                    }
                    code = rest;
                }
                _ => return None,
            }
        }
        if matches!(code,[Jump(next),Label(done),..] if *next==step && *done==exit) {
            Some((tr, len - code.len() + 2))
        } else {
            None
        }
    }
}

impl Module {
    pub fn fold_bit_loops(&mut self) {
        let old_base = self.zero_base();
        let old_len = self.data.len();
        for f in &mut self.funcs {
            if f.volatile || f.labels == 0 {
                continue;
            }
            let mut i = 0;
            while i + 20 < f.ops.len() {
                let start = i;
                i += 1;
                let [
                    Addr(index),
                    Kst(lo),
                    Store(counter @ (K::U | K::I)),
                    Pop,
                    Label(head),
                    Local(test, t),
                    Kst(hi),
                    Bin(B::Lt, u),
                    Jz(exit),
                    Jump(body),
                    Label(step),
                    Update(inc, w, 1),
                    Jump(back),
                    Label(entry),
                    Addr(dst),
                    ..,
                ] = f.ops[start..]
                else {
                    continue;
                };
                let k = match f.ops[start + 15..] {
                    [Dup, Load(k), ..] | [Local(_, k), ..] => k,
                    _ => continue,
                };
                if !matches!(k, K::U | K::UL)
                    || index != test
                    || index != inc
                    || index == dst
                    || head != back
                    || body != entry
                    || counter != t
                    || counter != u
                    || counter != w
                    || lo < 0
                    || hi <= lo
                    || counter.normalize(hi) != hi
                    || counter.normalize(lo) != lo
                    || hi - lo < (k.size() * 8 * 8) as i64
                {
                    continue;
                }
                let Some((tr, consumed)) =
                    Transform::parse(&f.ops[start + 14..], dst, k, step, exit)
                else {
                    continue;
                };
                let tr = tr.repeat((hi - lo) as u64);
                // Literal addresses remain tagged until we have accounted
                // for the change to the start of zero-initialized storage.
                let base = self.data.len().next_multiple_of(8);
                self.data.resize(base, 0);
                for &column in &tr.columns {
                    self.data
                        .extend_from_slice(&column.to_le_bytes()[..k.size()]);
                }
                let sum = f.slot(k.size());
                let replacement = [
                    Addr(sum),
                    Kst(tr.bias as i64),
                    Store(k),
                    Pop,
                    Addr(index),
                    Kst(0),
                    Store(counter),
                    Pop,
                    Label(head),
                    Addr(sum),
                    Local(sum, k),
                    Global(!base),
                    Local(index, counter),
                    Immediate(B::Mul, K::L, k.size() as i32),
                    Bin(B::Add, K::UL),
                    Load(k),
                    Local(dst, k),
                    Local(index, counter),
                    Bin(B::Shr, k),
                    Immediate(B::And, k, 1),
                    Bin(B::Mul, k),
                    Bin(B::Xor, k),
                    Store(k),
                    Pop,
                    Update(index, counter, 1),
                    Local(index, counter),
                    Kst(tr.columns.len() as i64),
                    Bin(B::Lt, counter),
                    Jz(exit),
                    Jump(head),
                    Label(exit),
                    Addr(dst),
                    Local(sum, k),
                    Store(k),
                    Pop,
                    Addr(index),
                    Kst(hi),
                    Store(counter),
                    Pop,
                ];
                f.ops.splice(start..start + 14 + consumed, replacement);
                i = start + replacement.len();
            }
        }
        let growth = self.zero_base() - old_base;
        if old_len != self.data.len() {
            for op in self.funcs.iter_mut().flat_map(|f| &mut f.ops) {
                if let Global(p) = op {
                    if *p > usize::MAX / 2 {
                        *p = !*p;
                    } else if *p >= old_base {
                        *p += growth;
                    }
                }
            }
        }
    }
}
