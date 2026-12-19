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
