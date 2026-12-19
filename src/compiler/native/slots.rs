//! Liveness of scalar frame slots. Ignore objects with an observable
//! address, mixed access widths, VLA state, or special aggregate storage.
//! One bit per candidate keeps the analysis small on the guest compiler.
use super::*;
use crate::compiler::ir::Op;
use alloc::collections::BTreeMap;

#[derive(Default)]
struct Variable {
    kind: Option<K>,
    count: usize,
    exclude: bool,
    index: u8,
}
const NONE: u8 = 64;
// Slot offsets are nonzero, because Function::slot allocates before
// returning the offset. Remove this temporary marker before emission.
pub(super) const REMOVED: Op = Addr(0);

fn accesses(f: &Function) -> (Vec<(usize, K)>, Vec<u8>) {
    let mut stats = BTreeMap::<usize, Variable>::new();
    for &op in &f.ops {
        match op {
            Local(s, k) | Save(s, k) | Update(s, k, _) => {
                let v = stats.entry(s).or_default();
                v.exclude |= *v.kind.get_or_insert(k) != k;
                v.count += 1;
            }
            Addr(s) | Pair(_, s) | StackAlloc(s) | StackFree(s) | ZeroVla(s) => {
                stats.entry(s).or_default().exclude = true;
            }
            _ => {}
        }
    }
    let mut vars = Vec::with_capacity(64.min(stats.len()));
    let mut order = stats
        .iter_mut()
        .filter(|(_, v)| !v.exclude)
        .collect::<Vec<_>>();
    if order.len() > 64 {
        order.sort_unstable_by_key(|(s, v)| (core::cmp::Reverse(v.count), **s));
    }
    for (&s, v) in order {
        v.index = vars.len() as u8;
        if vars.len() < 64 {
            vars.push((s, v.kind.unwrap()));
        }
    }
    let index = f
        .ops
        .iter()
        .map(|&op| match op {
            Local(s, _) | Save(s, _) | Update(s, _, _) if !stats[&s].exclude => stats[&s].index,
            _ => NONE,
        })
        .collect();
    (vars, index)
}

fn edge(f: &Function, op: Op, incoming: &[u64], live: u64) -> u64 {
    match op {
        Ret | RetCopy(_) => 0,
        Jump(l) => incoming[l],
        Jz(l) => live | incoming[l],
        Dispatch(i) => f.tables[i].targets().fold(0, |v, l| v | incoming[l]),
        _ => live,
    }
}

// Backwards fixed point. A deeply irreducible graph may take many
// rounds. On reaching the budget leave the function unchanged.
fn solve(f: &Function, ids: &[u8]) -> Option<Vec<u64>> {
    let mut incoming = vec![0u64; f.labels];
    if f.labels == 0 {
        return Some(incoming);
    }
    for _ in 0..32 {
        let mut changed = false;
        let mut live = 0;
        for (&op, &id) in f.ops.iter().zip(ids).rev() {
            if id != NONE {
                if matches!(op, Save(..)) {
                    live &= !(1 << id);
                } else {
                    live |= 1 << id;
                }
            } else if let Label(l) = op {
                changed |= incoming[l] != live;
                incoming[l] = live;
            } else {
                live = edge(f, op, &incoming, live);
            }
        }
        if !changed {
            return Some(incoming);
        }
    }
    None
}

pub(super) fn compact(f: &mut Function) {
    if !f.ops.iter().any(|op| matches!(op, Save(..))) {
        return;
    }
    let (vars, mut ids) = accesses(f);
    forward(f, &mut ids, vars.len());
    if vars.is_empty() {
        return;
    }
    let Some(incoming) = solve(f, &ids) else {
        return;
    };
    let mut conflict = vec![0u64; vars.len()];
    let mut live = 0;
    for (pc, &id) in ids.iter().enumerate().rev() {
        let op = f.ops[pc];
        if id == NONE {
            live = edge(f, op, &incoming, live);
            continue;
        }
        let bit = 1u64 << id;
        if matches!(op, Save(..) | Update(..)) {
            if live & bit == 0 {
                f.ops[pc] = if matches!(op, Save(..)) { Pop } else { REMOVED };
                continue;
            }
            live &= !bit;
            conflict[id as usize] |= live;
            if matches!(op, Save(..)) {
                continue;
            }
        }
        live |= bit;
    }
    // Form groups of equal-typed, disjoint live ranges. All parameters
    // arrive together, so a group can have at most one incoming argument.
    for i in 0..vars.len() {
        let mut mask = conflict[i];
        while mask != 0 {
            let n = mask.trailing_zeros() as usize;
            conflict[n] |= 1 << i;
            mask &= mask - 1;
        }
    }
    let mut groups = Vec::<(usize, K, u64)>::new();
    let mut slot = vec![0; vars.len()];
    for param in [true, false] {
        for (i, &(s, k)) in vars.iter().enumerate() {
            if param != (s <= f.params.len() * 8) {
                continue;
            }
            if !param
                && let Some((base, _, members)) = groups
                    .iter_mut()
                    .find(|(_, kind, mask)| *kind == k && *mask & conflict[i] == 0)
            {
                *members |= 1 << i;
                slot[i] = *base;
            } else {
                groups.push((s, k, 1 << i));
                slot[i] = s;
            }
        }
    }
    for (op, id) in f.ops.iter_mut().zip(ids) {
        if id == NONE {
            continue;
        }
        if let Local(s, _) | Save(s, _) | Update(s, ..) = op {
            *s = slot[id as usize];
        }
    }
    let mut out = 0;
    for i in 0..f.ops.len() {
        let op = f.ops[i];
        if op == REMOVED {
            continue;
        }
        if let Save(slot, k) = op
            && out > 0
            && f.ops[out - 1] == Local(slot, k)
        {
            out -= 1;
        } else if op == Pop
            && out != 0
            && matches!(
                f.ops[out - 1],
                Kst(_) | Local(..) | Func(_) | Global(_) | Addr(_)
            )
        {
            out -= 1;
        } else {
            f.ops[out] = op;
            out += 1;
        }
    }
    f.ops.truncate(out);
}

// Record simple definitions. A value copied in the entry block may be
// substituted throughout the function only when its source is immutable
// and the destination has exactly one definition. Other facts expire at
// the next join. Escaped variables are never assigned a candidate bit.
fn forward(f: &mut Function, ids: &mut [u8], n: usize) {
    let mut written = 0u64;
    let mut repeated = 0u64;
    for (&op, &id) in f.ops.iter().zip(ids.iter()) {
        if id != NONE && matches!(op, Save(..) | Update(..)) {
            let mask = 1u64 << id;
            repeated |= written & mask;
            written |= mask;
        }
    }
    let mut immutable = !written;
    let mut values = vec![None::<(Op, u8)>; n];
    let mut known = 0u64;
    let mut entry = true;
    for i in 0..f.ops.len() {
        let op = f.ops[i];
        let id = ids[i];
        if id == NONE {
            if matches!(
                op,
                Label(_) | Jz(_) | Jump(_) | Dispatch(_) | Ret | RetCopy(_)
            ) {
                entry = false;
                known &= immutable;
            }
            continue;
        }
        let mask = 1u64 << id;
        match op {
            Local(..) if known & mask != 0 => {
                let (v, source) = values[id as usize].unwrap();
                f.ops[i] = v;
                ids[i] = source;
            }
            Save(_, k) if i > 0 => {
                known &= !mask;
                let rhs = f.ops[i - 1];
                let source = ids[i - 1];
                let value = match rhs {
                    Kst(x) => Some((Kst(k.normalize(x)), NONE)),
                    Global(_) | Func(_) | Addr(_) if k.size() == 8 => Some((rhs, NONE)),
                    Local(_, t)
                        if t == k && source != NONE && immutable & (1u64 << source) != 0 =>
                    {
                        Some((rhs, source))
                    }
                    _ => None,
                };
                if entry && repeated & mask == 0 {
                    immutable |= mask;
                }
                if let Some(v) = value {
                    values[id as usize] = Some(v);
                    known |= mask;
                }
            }
            Update(..) | Save(..) => known &= !mask,
            _ => {}
        }
    }
}
