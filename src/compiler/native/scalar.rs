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

// A nonnegative range from a single dominating producer. Stop at any
// control-flow join, signed load or operation with an unknown result.
fn upper_bound(op: Op) -> Option<u64> {
    match op {
        Kst(v) => u64::try_from(v).ok(),
        Load(t) | Local(_, t) | Cast(_, t) | ReadBytes(t, _) if t.unsigned() && t.size() < 8 => {
            Some((1u64 << (t.size() * 8)) - 1)
        }
        Immediate(B::And, K::I | K::U | K::L | K::UL, n) if n >= 0 => Some(n as u64),
        Immediate(B::Shr, k @ (K::U | K::UL), n) if (0..(k.size() * 8) as i32).contains(&n) => {
            let mask = if k == K::U { u32::MAX as u64 } else { u64::MAX };
            Some(mask >> n)
        }
        Bin(b, _) if b.comparison() => Some(1),
        _ => None,
    }
}
fn fits(op: Op, k: K) -> bool {
    !k.real()
        && upper_bound(op).is_some_and(|max| {
            let width = k.size() * 8 - usize::from(!k.unsigned());
            width == 64 || max < 1u64 << width
        })
}

pub(super) fn simplify(f: &mut Function) {
    let code = &mut f.ops;
    let mut out = 0;
    for i in 0..code.len() {
        let mut op = code[i];
        match op {
            // The result of an integer comparison is exactly zero or one.
            // Fold another test against zero, including branch inversion.
            Bin(test @ (B::Eq | B::Ne), t)
                if !t.real()
                    && let [.., Bin(b, k), Kst(0)] = code[..out]
                    && b.comparison()
                    && !k.real() =>
            {
                code[out - 2] = Bin(
                    if test == B::Eq {
                        control::opposite(b)
                    } else {
                        b
                    },
                    k,
                );
                out -= 1;
                continue;
            }
            Cast(a, b)
                if Encoder::trivial_cast(a, b)
                    || (!a.real()
                        && !b.real()
                        && (discard_cast(&code[i + 1..], b)
                            || out > 0 && fits(code[out - 1], b))) =>
            {
                continue;
            }
            Immediate(B::Shr | B::Shl | B::Add | B::Sub | B::Or | B::Xor, k, 0)
            | Immediate(B::Mul, k, 1)
                if !k.real() && out > 0 && stack::canonical(code[out - 1], k) =>
            {
                continue;
            }
            Immediate(B::And, K::U | K::I | K::L | K::UL, n)
                if n >= 0
                    && (n as u32 + 1).is_power_of_two()
                    && out > 0
                    && upper_bound(code[out - 1]).is_some_and(|max| max <= n as u64) =>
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
// up to a full byte domain (1 KiB of offsets) at half occupancy. Require
// two thirds occupancy for larger lookup tables.
fn cover(t: &mut JumpTable, producer: Op) {
    let Some(domain) = upper_bound(producer).and_then(|v| v.checked_add(1)) else {
        return;
    };
    let Ok(start) = usize::try_from(t.low) else {
        return;
    };
    let span = (domain as usize).max(start.saturating_add(t.labels.len()));
    let extra = if span <= 256 {
        t.labels.len()
    } else {
        t.labels.len() / 2
    };
    if span > t.labels.len() + extra {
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
