//! Late simplifications on the stack IR. Perform these after induction
//! variable and loop analysis so that their type evidence is retained.
use super::*;
use crate::compiler::ir::Op;

fn discard_cast(code: &[Op], to: K) -> bool {
    match code {
        [Store(k), Pop, ..] | [Save(_, k), ..] => !k.real() && k.size() <= to.size(),
        _ => false,
    }
}

pub(super) fn simplify(f: &mut Function) {
    let code = &mut f.ops;
    let mut out = 0;
    for i in 0..code.len() {
        let mut op = code[i];
        match op {
            Cast(a, b)
                if Encoder::trivial_cast(a, b)
                    || (!a.real() && !b.real() && discard_cast(&code[i + 1..], b)) =>
            {
                continue;
            }
            Immediate(B::Add | B::Sub | B::Or | B::Xor, K::UL | K::L, 0)
            | Immediate(B::Mul, K::UL | K::L, 1) => continue,
            Bin(b @ (B::Add | B::Mul | B::And | B::Xor | B::Or), k) if !k.real() => {
                // Commuting a literal past a single scalar loads no new
                // memory and leaves every real operation in source order.
                match code[..out] {
                    [.., Kst(x), rhs @ Local(..)] if let Ok(n) = i32::try_from(x) => {
                        code[out - 2] = rhs;
                        out -= 1;
                        op = Immediate(b, k, n);
                    }
                    [.., Kst(x)] if b == B::And && x == u32::MAX as i64 && k.size() == 8 => {
                        out -= 1;
                        if discard_cast(&code[i + 1..], K::U) {
                            continue;
                        }
                        op = Cast(k, K::U);
                    }
                    [.., Kst(x)] if let Ok(n) = i32::try_from(x) => {
                        out -= 1;
                        op = Immediate(b, k, n);
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        code[out] = op;
        out += 1;
    }
    code.truncate(out);
    for (i, &op) in code.iter().enumerate() {
        if let Dispatch(id) = op
            && i != 0
        {
            cover(&mut f.tables[id], code[i - 1]);
        }
    }
    // Fold only offsets whose sole consumer is a discarded assignment.
    // The same stack-depth proof used for local destinations excludes
    // joins, escaping addresses, self-updates and volatile accesses.
    let mut changed = false;
    for i in 0..code.len() {
        let disp = match code[i] {
            Offset(n) => i32::try_from(n).ok(),
            Immediate(B::Add, K::UL | K::L, n) => Some(n),
            Immediate(B::Sub, K::UL | K::L, n) => n.checked_neg(),
            _ => continue,
        };
        if let Some(disp) = disp
            && let Some((n, k)) = Encoder::local_destination(&code[i + 1..])
        {
            code[i] = slots::REMOVED;
            code[i + 1 + n] = StoreAt(k, disp);
            code[i + 2 + n] = slots::REMOVED;
            changed = true;
        }
    }
    if changed {
        code.retain(|&op| op != slots::REMOVED);
    }
}

// A dense switch can use a total lookup when its immediate producer
// proves a small unsigned domain. Fill holes with the original default,
// and limit growth to half the table. A label or a wider load breaks the proof.
fn cover(t: &mut JumpTable, producer: Op) {
    let max = match producer {
        Local(_, K::U8) | Load(K::U8) | Cast(_, K::U8) => u8::MAX as usize,
        Local(_, K::U16) | Load(K::U16) | Cast(_, K::U16) => u16::MAX as usize,
        Immediate(B::And, K::I | K::U | K::L | K::UL, n) if n >= 0 => n as usize,
        Immediate(B::Shr, K::UL, n) if (48..64).contains(&n) => (u64::MAX >> n) as usize,
        _ => return,
    };
    let Ok(start) = usize::try_from(t.low) else {
        return;
    };
    let span = (max + 1).max(start.saturating_add(t.labels.len()));
    if span > t.labels.len() + t.labels.len() / 2 {
        return;
    }
    let len = t.labels.len();
    t.labels.resize(span, t.fallback);
    if start > 0 {
        t.labels.copy_within(0..len, start);
        t.labels[..start].fill(t.fallback);
        t.low = 0;
    }
    t.covered = true;
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn table_expansion_requires_a_proven_small_domain() {
        let cases = [(2, 0), (4, 1), (6, 2), (8, 3), (10, 4), (12, 5), (14, 6)];
        let mut t = JumpTable::dense(&cases, 7).unwrap();
        for producer in [
            Local(8, K::U),
            Load(K::I8),
            Label(9),
            Immediate(B::And, K::U, 255),
        ] {
            cover(&mut t, producer);
            assert!(!t.covered);
        }
        cover(&mut t, Immediate(B::And, K::U, 15));
        assert!(t.covered);
        assert_eq!(t.low, 0);
        assert_eq!(t.labels.len(), 16);
        for i in 0..16 {
            assert_eq!(
                t.target(i),
                cases.iter().find(|v| v.0 == i).map(|v| v.1).unwrap_or(7)
            );
        }
    }
}
