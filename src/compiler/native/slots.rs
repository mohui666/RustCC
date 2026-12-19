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
    index: usize,
}
const NONE: u8 = 64;
// Slot offsets are nonzero, because Function::slot allocates before
// returning the offset. Remove this temporary marker before emission.
pub(super) const REMOVED: Op = Addr(0);

// Signed and unsigned full-width values have identical register bits.
// Narrower integer loads require a specific extension.
pub(super) fn same_scalar(a: K, b: K) -> bool {
    a == b || matches!(a, K::L | K::UL) && matches!(b, K::L | K::UL)
}

fn accesses(f: &Function) -> (Vec<(usize, K)>, BTreeMap<usize, Variable>) {
    let mut stats = BTreeMap::<usize, Variable>::new();
    for &op in &f.ops {
        match op {
            Local(s, k) | Save(s, k) | Update(s, k, _) => {
                let v = stats.entry(s).or_default();
                v.exclude |= !same_scalar(*v.kind.get_or_insert(k), k);
                v.count += 1;
            }
            Addr(s) | Pair(_, s) | StackAlloc(s) | StackFree(s) | ZeroVla(s) => {
                stats.entry(s).or_default().exclude = true;
            }
            _ => {}
        }
    }
    let mut vars = Vec::with_capacity(stats.len());
    let mut order = stats
        .iter_mut()
        .filter(|(_, v)| !v.exclude)
        .collect::<Vec<_>>();
    if order.len() > 64 {
        order.sort_unstable_by_key(|(s, v)| (core::cmp::Reverse(v.count), **s));
    }
    for (&s, v) in order {
        v.index = vars.len();
        vars.push((s, v.kind.unwrap()));
    }
    (vars, stats)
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
fn solve(
    f: &Function,
    ids: &[u8],
    events: impl DoubleEndedIterator<Item = usize> + Clone,
) -> Option<Vec<u64>> {
    let mut incoming = vec![0u64; f.labels];
    if f.labels == 0 {
        return Some(incoming);
    }
    for _ in 0..32 {
        let mut changed = false;
        let mut live = 0;
        for i in events.clone().rev() {
            let (op, id) = (f.ops[i], ids[i]);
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

// Estimate local accesses and caller saves on the same scale. A shared
// continuation can execute along any incoming path. A backward edge
// gives the range from its target through its source a loop weight.
// End the path estimate at the next transfer of control.
pub(super) struct Weights {
    targets: Vec<(usize, usize)>,
    paths: usize,
    end: usize,
    calls: BTreeMap<usize, usize>,
}
impl Weights {
    pub(super) fn new(f: &Function) -> Self {
        let mut targets = vec![(0, 0); f.labels];
        if f.labels != 0 {
            for (i, &op) in f.ops.iter().enumerate() {
                if let Jump(l) | Jz(l) = op {
                    targets[l].0 += 1;
                    targets[l].1 = i;
                }
            }
        }
        Self {
            targets,
            paths: 1,
            end: 0,
            calls: BTreeMap::new(),
        }
    }
    pub(super) fn in_loop(&self, pc: usize) -> bool {
        pc < self.end
    }
    pub(super) fn visit(&mut self, pc: usize, op: Op) -> usize {
        match op {
            Label(l) => {
                self.paths += self.targets[l].0;
                self.end = self.end.max(self.targets[l].1);
            }
            Jump(_) | Ret | RetCopy(_) | Dispatch(_) => self.paths = 0,
            Jz(_) => self.paths = 1,
            _ => {}
        }
        let weight = self.paths.max(1) * if self.in_loop(pc) { 4 } else { 1 };
        if weight > 1 && matches!(op, Call(..) | Direct(..)) {
            self.calls.insert(pc, weight);
        }
        weight
    }
    pub(super) fn at_call(&self, pc: usize) -> usize {
        self.calls.get(&pc).copied().unwrap_or(1)
    }
}

// A caller-saved register is cheapest for a value dead at every call.
// A value crossing a few calls can also use one by saving only on those
// edges. Slots with aliases and unresolved liveness stay out of both sets.
#[derive(Default)]
pub(super) struct CallSites {
    blocked: u64,
    sites: Vec<(usize, [u64; 2])>,
}
// Find the best assignment for each pair of register capacities.
// Preserved registers cost a save and restore per function. Temporary
// registers cost spills only where the value is live across a call.
// Process capacities in reverse, so one input cannot claim two homes.
#[derive(Default, Clone, Copy)]
pub(super) struct Plan {
    pub(super) preserved: u64,
    pub(super) temporary: u64,
    gain: usize,
}
impl CallSites {
    pub(super) fn plan(
        &self,
        scores: impl Iterator<Item = (usize, bool)>,
        saved: usize,
        scratch: usize,
        overhead: usize,
        weight: impl Fn(usize) -> usize,
    ) -> Plan {
        let costs = self.costs(weight);
        let mut plans = [[Plan::default(); 9]; 10];
        for (i, (value, slot)) in scores.take(64).enumerate() {
            let bit = 1u64 << i;
            let benefit = value.saturating_sub(overhead);
            let temp = if slot && self.blocked & bit == 0 {
                value.saturating_sub(costs[i] + 2 * usize::from(costs[i] != 0))
            } else {
                0
            };
            if temp == 0 && benefit == 0 {
                continue;
            }
            for s in (0..=saved).rev() {
                for t in (0..=scratch).rev() {
                    let mut p = plans[s][t];
                    if s > 0 && benefit != 0 && plans[s - 1][t].gain + benefit > p.gain {
                        p = plans[s - 1][t];
                        p.gain += benefit;
                        p.preserved |= bit;
                    }
                    if t > 0 && temp != 0 && plans[s][t - 1].gain + temp > p.gain {
                        p = plans[s][t - 1];
                        p.gain += temp;
                        p.temporary |= bit;
                    }
                    plans[s][t] = p;
                }
            }
        }
        plans[saved][scratch]
    }

    pub(super) fn new(
        f: &Function,
        order: impl Iterator<Item = Option<usize>>,
        leaf: bool,
        scratch: bool,
    ) -> Self {
        let unavailable = || Self {
            blocked: u64::MAX,
            ..Self::default()
        };
        if !scratch {
            return unavailable();
        }
        if leaf {
            return Self::default();
        }
        let mut result = Self::default();
        let index = order
            .take(u64::BITS as usize)
            .enumerate()
            .filter_map(|(i, s)| s.map(|s| (s, i as u8)))
            .collect::<BTreeMap<_, _>>();
        let ids = f
            .ops
            .iter()
            .map(|&op| match op {
                Local(s, _) | Save(s, _) | Update(s, ..) => index.get(&s).copied().unwrap_or(NONE),
                Addr(s) => {
                    if let Some(&i) = index.get(&s) {
                        result.blocked |= 1u64 << i;
                    }
                    NONE
                }
                _ => NONE,
            })
            .collect::<Vec<_>>();
        let Some(incoming) = solve(f, &ids, 0..f.ops.len()) else {
            return unavailable();
        };
        let mut live = 0u64;
        // Walk backwards from the next call in this basic block.
        // An unmodified local already has a valid stack copy. If it
        // is also unread between the calls, skip the reload as well.
        let (mut clean, mut unread) = (0u64, 0u64);
        for (pc, (&op, &id)) in f.ops.iter().zip(&ids).enumerate().rev() {
            if id != NONE {
                let bit = 1u64 << id;
                unread &= !bit;
                if !matches!(op, Local(..)) {
                    clean &= !bit;
                }
                if matches!(op, Save(..)) {
                    live &= !bit;
                } else {
                    live |= bit;
                }
            } else if matches!(op, Call(..) | Direct(..)) {
                if live != 0 {
                    if let Some((_, masks)) = result.sites.last_mut() {
                        masks[0] &= !(clean & live);
                    }
                    result.sites.push((pc, [live, live & !unread]));
                }
                clean = live;
                unread = live;
            } else {
                if matches!(
                    op,
                    Label(_) | Jz(_) | Jump(_) | Dispatch(_) | Ret | RetCopy(_)
                ) {
                    clean = 0;
                    unread = 0;
                }
                live = edge(f, op, &incoming, live);
            }
        }
        result
    }

    fn costs(&self, weight: impl Fn(usize) -> usize) -> [usize; 64] {
        let mut costs = [0usize; 64];
        for &(pc, masks) in &self.sites {
            let cost = weight(pc);
            for mut live in masks {
                while live != 0 {
                    costs[live.trailing_zeros() as usize] += cost;
                    live &= live - 1;
                }
            }
        }
        costs
    }

    pub(super) fn spills(&self, reg_for: &[u8; 64]) -> Vec<(usize, [u8; 2])> {
        let mut plan = Vec::new();
        let mut selected = 0u64;
        for (i, &r) in reg_for.iter().enumerate() {
            if r != 0 {
                selected |= 1u64 << i;
            }
        }
        for &(pc, masks) in &self.sites {
            let spills = masks.map(|live| {
                let mut active = live & selected;
                let mut regs = 0;
                while active != 0 {
                    regs |= reg_for[active.trailing_zeros() as usize];
                    active &= active - 1;
                }
                regs
            });
            if spills != [0, 0] {
                plan.push((pc, spills));
            }
        }
        plan
    }
}

pub(super) fn compact(f: &mut Function) {
    if !f.ops.iter().any(|op| matches!(op, Save(..))) {
        return;
    }
    while compact_groups(f) {}
}

// A private induction variable with just an initializer, increment and
// comparison carries only a trip count. No outside edge may skip the
// initializer or enter the body. A single basic block also rules out
// another way to reach the update. Count in the unsigned type so that
// intervals spanning the signed boundary have a representable length.
fn countdowns(f: &mut Function, stats: &BTreeMap<usize, Variable>, vars: &mut [(usize, K)]) {
    if f.volatile || f.labels < 2 || !f.ops.iter().any(|op| matches!(op, Update(_, _, 1))) {
        return;
    }
    let mut refs = vec![0usize; f.labels];
    for &op in &f.ops {
        match op {
            Jump(l) | Jz(l) => refs[l] += 1,
            Dispatch(n) => {
                for l in f.tables[n].targets() {
                    refs[l] += 1;
                }
            }
            _ => {}
        }
    }
    let mut last = 0;
    let mut changed = false;
    for i in 0..f.ops.len() {
        let Label(test) = f.ops[i] else { continue };
        let entry = last;
        last = i;
        if entry < 3 || i <= entry + 1 || refs[test] != 1 {
            continue;
        }
        let [Kst(start), Save(slot, k), Jump(to), Label(body)] = f.ops[entry - 3..=entry] else {
            continue;
        };
        let [Local(x, t), Kst(end), Bin(B::Ge, u), Jz(back), ..] = f.ops[i + 1..] else {
            continue;
        };
        if test != to
            || body != back
            || refs[body] != 1
            || slot != x
            || k != t
            || k != u
            || !matches!(k, K::I | K::U | K::L | K::UL)
            || f.ops[i - 1] != Update(slot, k, 1)
            || slot <= f.params.len() * 8
            || k.normalize(start) != start
            || k.normalize(end) != end
            || if k.unsigned() {
                start as u64 >= end as u64
            } else {
                start >= end
            }
        {
            continue;
        }
        let v = &stats[&slot];
        if v.exclude || v.count != 3 {
            continue;
        }
        let counter = if k.size() == 4 { K::U } else { K::UL };
        vars[v.index].1 = counter;
        f.ops[entry - 3] = Kst(end.wrapping_sub(start));
        f.ops[entry - 2] = Save(slot, counter);
        f.ops[entry - 1] = REMOVED;
        f.ops[i - 1] = Update(slot, counter, -1);
        f.ops[i] = REMOVED;
        f.ops[i + 1] = Local(slot, counter);
        f.ops[i + 2] = Kst(0);
        f.ops[i + 3] = Bin(B::Eq, counter);
        changed = true;
    }
    if changed {
        f.ops.retain(|&op| op != REMOVED);
    }
}

fn compact_groups(f: &mut Function) -> bool {
    let (mut vars, stats) = accesses(f);
    countdowns(f, &stats, &mut vars);
    if vars.is_empty() {
        return false;
    }
    let index = |op| match op {
        Local(s, _) | Save(s, _) | Update(s, ..) if !stats[&s].exclude => Some(stats[&s].index),
        _ => None,
    };
    let width = u64::BITS as usize;
    let mut ids = vec![NONE; f.ops.len()];
    if vars.len() <= width {
        for (&op, id) in f.ops.iter().zip(&mut ids) {
            if let Some(i) = index(op) {
                *id = i as u8;
            }
        }
        batch(f, &vars, &mut ids, 0..f.ops.len());
    } else {
        // A group only needs its own reads and writes plus control flow.
        // Partition once, avoiding a full scan for every machine word in
        // large straight-line functions. Never coalesce across groups.
        let mut sites = vec![Vec::<(usize, u8)>::new(); vars.len().div_ceil(width)];
        let mut edges = Vec::new();
        for (pc, &op) in f.ops.iter().enumerate() {
            if let Some(i) = index(op) {
                sites[i / width].push((pc, (i % width) as u8));
            } else if matches!(
                op,
                Label(_) | Jump(_) | Jz(_) | Dispatch(_) | Ret | RetCopy(_)
            ) {
                edges.push(pc);
            }
        }
        let mut events = Vec::new();
        for (chunk, refs) in vars.chunks(width).zip(sites) {
            events.clear();
            let mut flow = edges.iter().copied().peekable();
            for &(pc, id) in &refs {
                while flow.peek().is_some_and(|&j| j < pc) {
                    events.push(flow.next().unwrap());
                }
                ids[pc] = id;
                events.push(pc);
            }
            events.extend(flow);
            batch(f, chunk, &mut ids, events.iter().copied());
            for (pc, _) in refs {
                ids[pc] = NONE;
            }
        }
    }
    cleanup(f);
    // Arguments and addressable objects retain their original locations.
    // Draw new offsets only from existing scalar slots, never from gaps
    // that may belong to a record, an over-aligned object or VLA state.
    let params = f.params.len() * 8;
    let mut frame = params.max(f.round_slot);
    let mut assigned = 0;
    let mut free = stats
        .iter()
        .filter_map(|(&s, v)| (s > params && !v.exclude).then_some(s));
    let mut slots = vec![0usize; vars.len()];
    for op in &mut f.ops {
        match op {
            Local(s, _) | Save(s, _) | Update(s, ..) => {
                let v = &stats[s];
                if !v.exclude && *s > params {
                    let dest = &mut slots[v.index];
                    if *dest == 0 {
                        *dest = free.next().unwrap();
                        assigned += 1;
                    }
                    *s = *dest;
                }
                frame = frame.max(*s);
            }
            Addr(s) | Pair(_, s) | StackAlloc(s) | StackFree(s) | ZeroVla(s) => {
                frame = frame.max(*s)
            }
            _ => {}
        }
    }
    debug_assert!(frame <= f.frame);
    f.frame = frame;
    // If coalescing greatly reduced a large candidate set, the surviving
    // groups may now fit together. Require geometric progress on each pass.
    vars.len() > width && assigned + f.params.len() <= vars.len() / 2
}

fn batch(
    f: &mut Function,
    vars: &[(usize, K)],
    ids: &mut [u8],
    events: impl DoubleEndedIterator<Item = usize> + Clone,
) {
    forward(f, ids, vars.len(), events.clone());
    let Some(incoming) = solve(f, ids, events.clone()) else {
        return;
    };
    let mut conflict = vec![0u64; vars.len()];
    let mut live = 0;
    for pc in events.clone().rev() {
        let id = ids[pc];
        let op = f.ops[pc];
        if id == NONE {
            live = edge(f, op, &incoming, live);
            continue;
        }
        let bit = 1u64 << id;
        // A store whose sole remaining read immediately follows it can
        // leave the producer on the expression stack. Retain conversions
        // that truncate or extend a noncanonical value.
        if let Local(s, k) = op
            && live & bit == 0
            && pc >= 2
            && ids[pc - 1] == id
            && f.ops[pc - 1] == Save(s, k)
            && stack::canonical(f.ops[pc - 2], k)
        {
            f.ops[pc - 1] = REMOVED;
            f.ops[pc] = REMOVED;
            ids[pc - 1] = NONE;
            ids[pc] = NONE;
            continue;
        }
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
    for i in events {
        let op = &mut f.ops[i];
        let id = ids[i];
        if id == NONE {
            continue;
        }
        if let Local(s, _) | Save(s, _) | Update(s, ..) = op {
            *s = slot[id as usize];
        }
    }
}

fn cleanup(f: &mut Function) {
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
fn forward(
    f: &mut Function,
    ids: &mut [u8],
    n: usize,
    events: impl Iterator<Item = usize> + Clone,
) {
    let mut written = 0u64;
    let mut repeated = 0u64;
    for i in events.clone() {
        let (op, id) = (f.ops[i], ids[i]);
        if id != NONE && matches!(op, Save(..) | Update(..)) {
            let mask = 1u64 << id;
            repeated |= written & mask;
            written |= mask;
        }
    }
    let mut immutable = !written;
    let mut values = vec![None::<(Op, u8)>; n];
    // Facts about copies of mutable sources are valid only up to
    // their next write, and never across a control-flow boundary.
    let mut users = vec![0u64; n];
    let mut stable = 0u64;
    let mut known = 0u64;
    let mut entry = true;
    for i in events {
        let op = f.ops[i];
        let id = ids[i];
        if id == NONE {
            if matches!(
                op,
                Label(_) | Jz(_) | Jump(_) | Dispatch(_) | Ret | RetCopy(_)
            ) {
                entry = false;
                known &= stable;
            }
            continue;
        }
        let mask = 1u64 << id;
        if matches!(op, Save(..) | Update(..)) {
            known &= !(mask | users[id as usize]);
            users[id as usize] = 0;
        }
        match op {
            Local(..) if known & mask != 0 => {
                let (v, source) = values[id as usize].unwrap();
                f.ops[i] = v;
                ids[i] = source;
            }
            Save(_, k) if i > 0 => {
                let rhs = f.ops[i - 1];
                let source = ids[i - 1];
                let value = match rhs {
                    Kst(x) => Some((Kst(k.normalize(x)), NONE)),
                    Global(_) | Func(_) | Addr(_) if k.size() == 8 && rhs != REMOVED => {
                        Some((rhs, NONE))
                    }
                    Local(_, t)
                        if source != NONE
                            && source != id
                            && (t == k || Encoder::trivial_cast(t, k)) =>
                    {
                        Some((rhs, source))
                    }
                    _ => None,
                };
                if entry && repeated & mask == 0 {
                    immutable |= mask;
                }
                if let Some(v) = value {
                    if v.1 != NONE && immutable & (1u64 << v.1) == 0 {
                        users[v.1 as usize] |= mask;
                    } else if immutable & mask != 0 {
                        stable |= mask;
                    }
                    values[id as usize] = Some(v);
                    known |= mask;
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use alloc::{format, string::String};
    use core::fmt::Write;

    #[test]
    fn shared_spills_and_register_classes() {
        use super::*;
        let mut program = crate::analyze("int main(void){return 0;}").unwrap();
        let f = &mut program.0.funcs[0];
        let call = Op::direct(0, 0);
        f.ops = vec![
            call,
            Pop,
            call,
            Pop,
            Local(8, K::I),
            Pop,
            call,
            Pop,
            Update(8, K::I, 1),
            call,
            Pop,
            Local(8, K::I),
            Ret,
        ];
        let calls = CallSites::new(f, [Some(8), Some(16)].into_iter(), false, true);
        // No reads before the second call. The third needs a reload,
        // and only the fourth needs a new copy of the updated value.
        assert_eq!(
            calls.sites,
            [(9, [1, 1]), (6, [0, 1]), (2, [0, 1]), (0, [1, 0])]
        );
        let plan = calls.plan([(12, true), (15, true)].into_iter(), 1, 1, 6, |_| 1);
        assert_eq!((plan.preserved, plan.temporary), (1, 2));
        // A branch cannot rely on the earlier call having executed.
        f.labels = 1;
        f.ops = vec![
            Kst(0),
            Jz(0),
            call,
            Pop,
            Label(0),
            call,
            Pop,
            Local(8, K::I),
            Ret,
        ];
        let calls = CallSites::new(f, [Some(8)].into_iter(), false, true);
        assert_eq!(calls.sites, [(5, [1, 1]), (2, [1, 1])]);
    }

    #[test]
    fn overlapping_and_disjoint_lifetimes_across_words() {
        for count in [63, 64, 65, 129, 271] {
            let mut start = String::new();
            let mut end = String::new();
            let mut chain = String::new();
            for i in 1..=count {
                writeln!(start, "unsigned a{i}=s+{i}u; s^=a{i}*13u;").unwrap();
                writeln!(end, "s=s*5u+a{i};").unwrap();
                writeln!(chain, "unsigned b{i}=s+{i}u; s^=b{i}*13u;").unwrap();
            }
            let source = format!(
                r#"
                unsigned wide(unsigned s,unsigned n){{
                    alignas(64) unsigned head[3]={{s,7,3}};
                    unsigned v[n];v[0]=n;
                    {start}
                    unsigned *p=&a1;
                    for (unsigned j=0;j<n;j++) {{
                        if (j%3) *p+=head[j%3];
                        else a1^=v[0]+j;
                    }}
                    {end}
                    return s;
                }}
                unsigned narrow(unsigned s){{{chain}return s;}}
                int main(void){{return (wide(79u,11u)^narrow(32u))&255u;}}
            "#
            );
            let mut p = crate::analyze(&source).unwrap();
            let expected = p.run().unwrap().0;
            p.optimize_size_and_calls();
            assert_eq!(p.run().unwrap().0, expected, "{count}");
            let f = p.0.funcs.iter().find(|f| f.name == "narrow").unwrap();
            assert!(
                f.frame <= (f.params.len() + 3) * 8,
                "{count} used {}",
                f.frame
            );
        }
    }
}
