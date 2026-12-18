//! Move dense constant initializers into the writable image. Sparse
//! objects retain virtual zero storage. Addresses are still symbolic here,
//! so the same layout works for the interpreter, objects and executables.
use super::{
    Module,
    Op::{self, *},
};
use alloc::vec::Vec;
use core::ops::Range;

struct Slot {
    base: usize,
    size: usize,
    align: usize,
    address: Option<usize>,
}
#[derive(Default)]
pub(crate) struct Layout {
    slots: Vec<Slot>,
    pub initializers: Vec<Range<usize>>,
}

impl Layout {
    pub fn allocate(&mut self, base: usize, size: usize, align: usize) {
        self.slots.push(Slot {
            base,
            size,
            align,
            address: None,
        });
    }
    pub fn alignment(&self, address: usize) -> usize {
        self.slots[self.index(address)].align
    }
    fn index(&self, p: usize) -> usize {
        self.slots.partition_point(|s| s.base <= p) - 1
    }
    pub fn address(&self, p: usize, zero: usize) -> usize {
        if p > usize::MAX / 2 {
            return !p;
        }
        if p < 8 {
            return zero + p;
        }
        let s = &self.slots[self.index(p)];
        let a = s.address.unwrap();
        let base = if a > usize::MAX / 2 { !a } else { zero + a };
        // TLS references point just past the per-object header.
        base + (p - s.base)
    }
    pub fn place(&mut self, m: &mut Module) {
        let code = &mut m.funcs[0].ops;
        let mut read = 0;
        let mut write = 0;
        let mut patches = Vec::new();
        let mut values = Vec::new();
        for range in core::mem::take(&mut self.initializers) {
            let [Global(addr), ..] = code[range.clone()] else {
                continue;
            };
            let id = self.index(addr);
            let slot = &mut self.slots[id];
            if addr != slot.base || slot.address.is_some() {
                continue;
            }
            let from = range.start;
            let mut start = from;
            if matches!(code[range.clone()], [Global(_), Clear(n), ..] if n == slot.size) {
                start += 2;
            }
            let pos = m.data.len().next_multiple_of(slot.align);
            let end = pos + slot.size;
            // Bound the amount of file-backed data by the code it
            // replaces. In particular, never materialize huge sparse arrays.
            let old = m.data.len();
            if end - old <= (range.end - start) * 4 {
                m.data.resize(end, 0);
                let (pool, storage) = m.data.split_at_mut(pos);
                patches.clear();
                if encode(
                    addr,
                    &code[start..range.end],
                    pool,
                    storage,
                    &mut patches,
                    &mut values,
                ) {
                    start = range.end - patches.len();
                    code[start..range.end].copy_from_slice(&patches);
                    if storage.iter().any(|&b| b != 0) {
                        slot.address = Some(!pos);
                    } else {
                        m.data.truncate(old);
                    }
                } else {
                    m.data.truncate(old);
                }
            }
            if start != from {
                code.copy_within(read..from, write);
                write += from - read;
                read = start;
            }
        }
        code.copy_within(read.., write);
        code.truncate(write + code.len() - read);
        let mut zero = 8usize;
        for slot in &mut self.slots {
            if slot.address.is_none() {
                zero = zero.next_multiple_of(slot.align);
                slot.address = Some(zero);
                zero += slot.size;
            }
        }
        m.zero_size = zero;
    }
}

// Roll back the complete object if any store cannot be evaluated. Preserve
// address relocations in program order. A later overlapping store could
// override such a relocation, so it must stay in the same instruction stream.
fn encode(
    addr: usize,
    mut ops: &[Op],
    pool: &[u8],
    dest: &mut [u8],
    patches: &mut Vec<Op>,
    values: &mut Vec<i64>,
) -> bool {
    let mut deferred_end = 0;
    while let [Global(base), rest @ ..] = ops {
        if *base != addr {
            return false;
        }
        let (off, rest) = match rest {
            [Offset(n), tail @ ..] => (*n as usize, tail),
            tail => (0, tail),
        };
        if off < deferred_end {
            return false;
        }
        let Some(out) = dest.get_mut(off..) else {
            return false;
        };
        match rest {
            [Clear(n), tail @ ..] if *n <= out.len() => {
                out[..*n].fill(0);
                ops = tail;
            }
            [Kst(_), ..] => {
                let Some((v, n, tail)) = scalar(rest, values) else {
                    return false;
                };
                if n > out.len() {
                    return false;
                }
                out[..n].copy_from_slice(&v.to_le_bytes()[..n]);
                ops = tail;
            }
            [Global(src), Copy(n), Pop, tail @ ..] if *n <= out.len() => {
                let Some(bytes) = pool.get(!src..).and_then(|s| s.get(..*n)) else {
                    return false;
                };
                out[..*n].copy_from_slice(bytes);
                ops = tail;
            }
            [Global(_) | Func(_), Store(k), Pop, tail @ ..]
            | [Global(_) | Func(_), Offset(_), Store(k), Pop, tail @ ..]
                if k.size() <= out.len() =>
            {
                deferred_end = off + k.size();
                patches.extend_from_slice(&ops[..ops.len() - tail.len()]);
                ops = tail;
            }
            _ => return false,
        }
    }
    ops.is_empty()
}

fn scalar<'a>(mut ops: &'a [Op], stack: &mut Vec<i64>) -> Option<(i64, usize, &'a [Op])> {
    stack.clear();
    while let Some((&op, tail)) = ops.split_first() {
        match op {
            Kst(v) => stack.push(v),
            Cast(a, b) => {
                let v = stack.last_mut()?;
                *v = a.cast(*v, b);
            }
            Bin(b, k) => {
                let y = stack.pop()?;
                let x = stack.last_mut()?;
                *x = b.eval(k, *x, y)?;
            }
            Store(k) if stack.len() == 1 && matches!(tail.first(), Some(Pop)) => {
                return Some((stack[0], k.size(), &tail[1..]));
            }
            _ => return None,
        }
        ops = tail;
    }
    None
}
