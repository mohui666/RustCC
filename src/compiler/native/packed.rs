//! Adjacent byte loads with a common, side-effect-free base. Restrict
//! every intermediate to values whose zero-extended representation is
//! unchanged by promotions. Never widen the byte range being read.
use super::*;
use crate::compiler::ir::Op;

fn address(code: &[Op]) -> Option<(&[Op], i64)> {
    let (head, off) = match code {
        [p @ .., Offset(n)] => (p, *n),
        [p @ .., Immediate(B::Add, K::UL | K::L, n)] => (p, i64::from(*n)),
        [p @ .., Immediate(B::Sub, K::UL | K::L, n)] => (p, -i64::from(*n)),
        _ => (code, 0),
    };
    Some((expression(head)?, off))
}

fn expression(head: &[Op]) -> Option<&[Op]> {
    let mut need = 1;
    for (len, op) in head.iter().rev().take(32).enumerate() {
        match op {
            Kst(_) | Local(..) | Addr(_) | Global(_) => need -= 1,
            Immediate(_, k, _) if !k.real() => {}
            Load(_) | Offset(_) => {}
            Cast(a, b) if !a.real() && !b.real() => {}
            Bin(_, k) if !k.real() => need += 1,
            _ => return None,
        }
        if need == 0 {
            return Some(&head[head.len() - len - 1..]);
        }
    }
    None
}

fn next_address<'a>(code: &'a [Op], base: &[Op], off: i64) -> Option<&'a [Op]> {
    let code = code.strip_prefix(base)?;
    match code {
        [Offset(n), tail @ ..] if *n == off => Some(tail),
        [Immediate(B::Add, K::UL | K::L, n), tail @ ..] if i64::from(*n) == off => Some(tail),
        [Immediate(B::Sub, K::UL | K::L, n), tail @ ..] if -i64::from(*n) == off => Some(tail),
        _ if off == 0 => Some(code),
        _ => None,
    }
}

fn holds(k: K, bits: usize) -> bool {
    !k.real() && bits + usize::from(!k.unsigned()) <= k.size() * 8
}

fn term(mut code: &[Op]) -> Option<(&[Op], usize)> {
    let [Load(K::U8), rest @ ..] = code else {
        return None;
    };
    code = rest;
    let mut shift = 0;
    while let [Cast(a, b), rest @ ..] = code {
        if a.real() || !holds(*b, 8) {
            return None;
        }
        code = rest;
    }
    if let [Immediate(B::Shl, k, n), rest @ ..] = code {
        shift = usize::try_from(*n).ok()?;
        if !holds(*k, shift + 8) {
            return None;
        }
        code = rest;
        while let [Cast(a, b), rest @ ..] = code {
            if a.real() || !holds(*b, shift + 8) {
                return None;
            }
            code = rest;
        }
    }
    Some((code, shift))
}

fn read(before: &[Op], code: &[Op]) -> Option<(usize, Op)> {
    let (tail, high) = term(code)?;
    let (base, off) = address(before)?;
    for k in [K::UL, K::U, K::U16] {
        let big = high != 0;
        if big && high != 8 * (k.size() - 1) {
            continue;
        }
        let mut rest = tail;
        for i in 1..k.size() {
            let Some(next) = next_address(rest, base, off.checked_add(i as i64)?) else {
                break;
            };
            let Some((after, shift)) = term(next) else {
                break;
            };
            let [Bin(B::Or | B::Xor | B::Add, ty), after @ ..] = after else {
                break;
            };
            let expected = if big { high - 8 * i } else { 8 * i };
            if shift != expected || !holds(*ty, high.max(shift) + 8) {
                break;
            }
            rest = after;
            if i + 1 == k.size() {
                return Some((code.len() - rest.len(), ReadBytes(k, big)));
            }
        }
    }
    None
}

// Between consecutive stores a pointer (or the value being split) may
// itself have been overwritten through the pointer. Only expressions
// depending on constants and nonescaping locals are safe to reuse.
fn stable(full: &[Op], expr: &[Op]) -> bool {
    expr.iter().all(|&op| match op {
        Load(_) | Addr(_) => false,
        Local(slot, _) => !full.iter().any(
            |&op| matches!(op,Addr(s)|Pair(_,s)|StackAlloc(s)|StackFree(s)|ZeroVla(s) if s==slot),
        ),
        _ => true,
    })
}

fn write(full: &[Op], dst: usize, src: usize) -> Option<(usize, usize, Op)> {
    let code = &full[src..];
    let [Cast(t, K::U8), Store(K::U8), Pop, tail @ ..] = code else {
        return None;
    };
    if t.real() {
        return None;
    }
    let (prefix, high) = match &full[..dst] {
        [p @ .., Immediate(B::Shr, k, n)] if k == t => (p, usize::try_from(*n).ok()?),
        p => (p, 0),
    };
    let value = expression(prefix)?;
    let (base, off) = address(&prefix[..prefix.len() - value.len()])?;
    for k in [K::UL, K::U, K::U16] {
        let big = high != 0;
        if k.size() > t.size() || (big && high != 8 * (k.size() - 1)) {
            continue;
        }
        let mut rest = tail;
        for i in 1..k.size() {
            let Some(next) = next_address(rest, base, off.checked_add(i as i64)?) else {
                break;
            };
            let Some(mut next) = next.strip_prefix(value) else {
                break;
            };
            let shift = if big { high - 8 * i } else { 8 * i };
            if shift != 0 {
                let Some(after) = next.strip_prefix(&[Immediate(B::Shr, *t, shift as i32)]) else {
                    break;
                };
                next = after;
            }
            let Some(after) = next.strip_prefix(&code[..3]) else {
                break;
            };
            rest = after;
            if i + 1 == k.size() && stable(full, base) && stable(full, value) {
                return Some((prefix.len(), code.len() - rest.len(), WriteBytes(k, big)));
            }
        }
    }
    None
}

pub(super) fn fold(f: &mut Function) {
    let code = &mut f.ops;
    let mut dst = 0;
    let mut src = 0;
    while src < code.len() {
        let op = code[src];
        if op == Load(K::U8)
            && let Some((n, op)) = read(&code[..dst], &code[src..])
        {
            code[dst] = op;
            dst += 1;
            src += n;
            continue;
        }
        if matches!(op, Cast(_, K::U8))
            && let Some((pos, n, op)) = write(code, dst, src)
        {
            code[pos] = op;
            dst = pos + 1;
            src += n;
            continue;
        }
        code[dst] = op;
        src += 1;
        dst += 1;
    }
    code.truncate(dst);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_merge_adjacent_plain_accesses() {
        let mut p = crate::analyze(
            "
            typedef unsigned char byte;
            int read2(byte *p){return p[2]<<8|p[3];}
            int readv(volatile byte *p){return p[2]<<8|p[3];}
            int gap(byte *p){return p[0]<<8|p[2];}
            int lost(byte *p){return (byte)(p[0]<<8)|p[1];}
            void put2(byte *p,unsigned v){p[0]=v;p[1]=v>>8;}
            void putv(volatile byte *p,unsigned v){p[0]=v;p[1]=v>>8;}
            unsigned alias(unsigned v){byte *p=(byte*)&v;p[0]=v>>8;p[1]=v;return v;}
            int main(void){return 0;}
        ",
        )
        .unwrap();
        p.optimize_size_and_calls();
        let ops = |name: &str| &p.0.funcs.iter().find(|f| f.name == name).unwrap().ops;
        assert!(ops("read2").contains(&ReadBytes(K::U16, true)));
        assert!(ops("put2").contains(&WriteBytes(K::U16, false)));
        for name in ["readv", "gap", "lost", "putv", "alias"] {
            assert!(
                !ops(name)
                    .iter()
                    .any(|op| matches!(op, ReadBytes(..) | WriteBytes(..))),
                "{name}"
            );
        }
    }
}
