//! Late control-flow layout. Keep the private labels of counted kernels
//! intact until instruction selection. All other basic blocks may refer
//! to each other by label, including jumps into and out of a loop.
use super::*;
use crate::compiler::ir::Op;
use core::ops::Range;

struct Loop {
    test: Range<usize>,
    step: Range<usize>,
    body: usize,
    end: usize,
}

impl Loop {
    fn parse(ops: &[Op], at: usize, offsets: &[usize]) -> Option<Self> {
        let Label(head) = ops[at] else { return None };
        for i in at + 1..ops.len().min(at + 41) {
            let Jz(exit) = ops[i] else {
                if matches!(ops[i], Label(_) | Jump(_) | Dispatch(_) | Ret | RetCopy(_)) {
                    return None;
                }
                continue;
            };
            let end = offsets[exit].checked_sub(1)?;
            if end <= i || end >= ops.len() {
                continue;
            }
            if ops[end] == Jump(head) {
                return Some(Self {
                    test: at..i + 1,
                    step: 0..0,
                    body: i + 1,
                    end,
                });
            }
            // In a for statement the update precedes the body in
            // source order. Continue jumps to the update, not the test.
            if let [Jump(body), Label(step), ..] = ops[i + 1..]
                && let entry = offsets[body]
                && i + 2 < entry
                && entry < end
                && ops[entry - 1] == Jump(head)
                && ops[end] == Jump(step)
            {
                return Some(Self {
                    test: at..i + 1,
                    step: i + 2..entry - 1,
                    body: entry + 1,
                    end,
                });
            }
        }
        None
    }
}

fn layout(f: &mut Function) {
    let ops = core::mem::take(&mut f.ops);
    let mut offsets = vec![usize::MAX; f.labels];
    // Rotating a while-loop can add a new label and initial jump.
    let mut extra = 0;
    for (i, &op) in ops.iter().enumerate() {
        match op {
            Label(id) => offsets[id] = i,
            Jump(id) if offsets[id] != usize::MAX => extra += 2,
            _ => {}
        }
    }
    let mut delayed = Vec::<(Loop, usize)>::new();
    let mut pc = 0;
    let mut out = Vec::with_capacity(ops.len() + extra);
    while pc < ops.len() {
        if delayed.last().is_some_and(|(lp, _)| lp.end == pc) {
            let (lp, body) = delayed.pop().unwrap();
            out.extend_from_slice(&ops[lp.step]);
            out.extend_from_slice(&ops[lp.test]);
            out.push(Jump(body));
        } else if let Label(head) = ops[pc]
            && let Some(lp) = Loop::parse(&ops, pc, &offsets)
            && delayed.last().is_none_or(|(outer, _)| lp.end < outer.end)
        {
            let body = if lp.step.is_empty() {
                f.label()
            } else if let Label(id) = ops[lp.body - 1] {
                id
            } else {
                unreachable!()
            };
            out.extend([Jump(head), Label(body)]);
            pc = lp.body;
            delayed.push((lp, body));
            continue;
        } else {
            out.push(ops[pc]);
        }
        pc += 1;
    }
    debug_assert!(delayed.is_empty());
    f.ops = out;
}

// Invert a branch over a jump. For floating-point inequalities the
// unordered result rules out replacing the comparison by its opposite.
fn invert(code: &mut Vec<Op>) {
    if let [.., Kst(0), Bin(B::Eq, K::UL)] = **code {
        code.truncate(code.len() - 2);
        return;
    }
    if let Some(Bin(b, k)) = code.last_mut()
        && b.comparison()
        && !k.real()
    {
        *b = opposite(*b);
    } else {
        code.extend([Kst(0), Bin(B::Eq, K::UL)]);
    }
}

fn simplify(f: &mut Function) {
    let mut next: Vec<_> = (0..f.labels).collect();
    let mut dest = None;
    for &op in f.ops.iter().rev() {
        dest = match op {
            Jump(to) => Some(to),
            Label(l) => {
                next[l] = dest.unwrap_or(l);
                Some(next[l])
            }
            _ => None,
        };
    }
    // Bound the work even if the source contains cyclic goto chains.
    for _ in 0..4 {
        let mut changed = false;
        for i in 0..next.len() {
            let through = next[next[i]];
            if through != next[i] {
                next[i] = through;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    let mut used = vec![false; f.labels];
    let mut edge = |id: &mut usize| {
        *id = next[*id];
        used[*id] = true;
    };
    for op in &mut f.ops {
        if let Jz(id) | Jump(id) = op {
            edge(id);
        }
    }
    for table in &mut f.tables {
        edge(&mut table.fallback);
        table.labels.iter_mut().for_each(&mut edge);
    }
    f.ops.retain(|op| !matches!(*op,Label(l) if !used[l]));
    f.remove_unreachable();
    let old = core::mem::take(&mut f.ops);
    let mut ops = Vec::with_capacity(old.len());
    let mut i = 0;
    while i < old.len() {
        if let [Jz(a), Jump(b), Label(c), ..] = old[i..]
            && a == c
        {
            invert(&mut ops);
            ops.push(Jz(b));
            i += 2;
            continue;
        }
        if let [Jz(a), Label(b), ..] = old[i..]
            && a == b
        {
            ops.push(Pop);
        } else {
            ops.push(old[i]);
        }
        i += 1;
    }
    used.fill(false);
    for &op in &ops {
        match op {
            Jz(id) | Jump(id) => used[id] = true,
            Dispatch(n) => {
                for l in f.tables[n].targets() {
                    used[l] = true;
                }
            }
            _ => {}
        }
    }
    ops.retain(|op| !matches!(*op,Label(l) if !used[l]));
    f.ops = ops;
}

impl Module {
    pub(crate) fn optimize_flow(&mut self, keep_back_edges: bool) {
        // The cooperative guest scheduler relies on unconditional back edges.
        let scheduler = keep_back_edges
            || self
                .funcs
                .iter()
                .any(|f| f.runtime && f.name == "thrd_create");
        for (id, f) in self.funcs.iter_mut().enumerate() {
            if f.labels != 0
                && !f.volatile
                && f.ops.iter().enumerate().any(|(i, op)| {
                    matches!(op, Label(_))
                        && (patterns::Counted::parse(&f.ops[i..]).is_some()
                            || patterns::ByteLoop::parse(&f.ops[i..]).is_some())
                })
            {
                continue;
            }
            let refs = if f.labels != 0 && !scheduler {
                layout(f);
                simplify(f);
                select_values(f)
            } else {
                Vec::new()
            };
            local_stores(f, &refs);
            consume_at_edges(f, &refs);
            if !scheduler {
                tail_recursion(f, id);
            }
            slots::compact(f);
            packed::fold(f);
            scalar::simplify(f);
        }
    }
}

// Defer a parameter's own integer increment across side-effect-free
// arguments. They still see the old value. Leave nontrivial evaluations
// on the ordinary expression stack and do not move loads across writes.
fn tail_arguments(f: &mut Function) {
    let mut pos = f.ops.len();
    let mut update = None;
    'arg: for (i, &k) in f.params.iter().enumerate().rev() {
        let end = pos;
        let mut values = 1;
        while values != 0 {
            if pos == 0 {
                break 'arg;
            }
            pos -= 1;
            match f.ops[pos] {
                Local(..) | Kst(_) | Global(_) | Func(_) => values -= 1,
                Cast(..) | Immediate(..) | Offset(_) | Load(_) | LeadingZeros => {}
                Bin(..) | Select(..) => values += 1,
                _ => break 'arg,
            }
        }
        let slot = (i + 1) * 8;
        if let [Local(a, t), Immediate(b, u, x)] = f.ops[pos..end]
            && matches!(k, K::I | K::U | K::L | K::UL)
            && a == slot
            && t == k
            && u == k
            && let Some(n) = match b {
                B::Add => Some(x),
                B::Sub => x.checked_neg(),
                _ => None,
            }
        {
            f.ops.drain(pos..end);
            update = Some((slot, Update(slot, k, n)));
            break;
        }
    }
    for (i, &k) in f.params.iter().enumerate().rev() {
        let slot = (i + 1) * 8;
        if update.is_none_or(|(s, _)| s != slot) {
            f.ops.push(Save(slot, k));
        }
    }
    if let Some((_, op)) = update {
        f.ops.push(op);
    }
}

impl Function {
    pub(crate) fn lower_local_stores(&mut self) {
        local_stores(self, &[]);
    }

    // Tail calls can discard the caller only if no pointer into that
    // frame or saved continuation could still be used by the callee.
    pub(super) fn reusable_frame(&self) -> bool {
        !self.variadic
            && !self.returns_record
            && !self.volatile
            && !self.ops.iter().any(|op| {
                matches!(
                    op,
                    Addr(_)
                        | Pair(..)
                        | Va
                        | StackAlloc(_)
                        | StackFree(_)
                        | ZeroVla(_)
                        | Trap(_)
                        | RetCopy(_)
                )
            })
    }
}

// At a direct self-call immediately returned to the caller, all arguments
// have already been evaluated. Keep their values on the expression stack
// until every argument is ready, including for a permutation such as
// f(y, x). A frame with an observable address or nonlocal continuation
// must remain alive throughout the nested call.
fn tail_recursion(f: &mut Function, id: usize) {
    let argc = f.params.len();
    let tail = |code: &[Op]| matches!(code,[Direct(to,n,_),Ret,..] if *to==id && *n as usize==argc);
    if !f.ops.windows(2).any(tail) || !f.reusable_frame() {
        return;
    }
    let top = f.label();
    let old = core::mem::take(&mut f.ops);
    f.ops.reserve(old.len() + f.params.len());
    // A short initial guard (a conditional return is common) can
    // branch directly back into the body from a recursive edge.
    let mut start = 0;
    for (i, &op) in old.iter().take(10).enumerate() {
        match op {
            Jz(l)
                if old
                    .iter()
                    .skip(i + 1)
                    .take(32)
                    .take_while(|&&op| op != Label(l))
                    .any(|&op| op == Ret) =>
            {
                start = i + 1;
                break;
            }
            Local(..) | Kst(_) | Global(_) | Load(_) | Bin(..) | Cast(..) | Immediate(..)
            | Offset(_) => {}
            _ => break,
        }
    }
    f.ops.extend_from_slice(&old[..start]);
    f.ops.push(Label(top));
    let mut pc = start;
    while pc < old.len() {
        if tail(&old[pc..]) {
            tail_arguments(f);
            f.ops.extend_from_slice(&old[..start]);
            f.ops.push(Jump(top));
            pc += 2;
        } else {
            f.ops.push(old[pc]);
            pc += 1;
        }
    }
}

// Execute the first consumer of a merge on each incoming path. An
// unconditional edge can store, discard or return its value without a
// temporary stack round trip. Keep all other edges, including switch
// targets, on the ordinary evaluation-stack convention.
fn consume_at_edges(f: &mut Function, refs: &[usize]) {
    if refs.is_empty() {
        return;
    }
    let mut consumers = vec![None; refs.len()];
    for (pc, &op) in f.ops.iter().enumerate() {
        if let Label(l) = op {
            // Store conversion already discards the same high bits.
            // Keep floating conversions and their exceptions in place.
            consumers[l] = match f.ops[pc + 1..] {
                [op @ (Save(..) | Pop | Ret), ..] => Some((op, 1)),
                [Cast(a, b), op @ Save(_, k), ..]
                    if !a.real() && !b.real() && !k.real() && k.size() <= b.size() =>
                {
                    Some((op, 2))
                }
                _ => None,
            };
        }
    }
    let mut any = false;
    for &op in &f.ops {
        match op {
            Jump(l) if consumers[l].is_some() => any = true,
            Jz(l) => consumers[l] = None,
            Dispatch(i) => {
                for l in f.tables[i].targets() {
                    consumers[l] = None;
                }
            }
            _ => {}
        }
    }
    if !any {
        return;
    }
    let old = core::mem::take(&mut f.ops);
    // Each non-return edge can grow by exactly one instruction.
    let extra = old
        .iter()
        .filter(|&&op| matches!(op,Jump(l) if consumers[l].is_some_and(|(action,_)|action!=Ret)))
        .count();
    f.ops.reserve_exact(old.len() + extra);
    let mut ops = old.into_iter();
    while let Some(op) = ops.next() {
        match op {
            Jump(l) if let Some((action, _)) = consumers[l] => {
                f.ops.push(action);
                if action != Ret {
                    f.ops.push(op);
                }
            }
            Label(l) if let Some((action, len)) = consumers[l] => {
                // Keep the action for fallthrough. The other arm
                // arrives just after it, or returns directly.
                let next = ops.nth(len - 1);
                debug_assert_eq!(next, Some(action));
                f.ops.push(action);
                if action != Ret {
                    f.ops.push(op);
                }
            }
            _ => f.ops.push(op),
        }
    }
}

// A local destination can remain below a conditional even after inlining
// adds nested branches and loops. Count only values above the destination.
// All paths to a label must agree on their height, all incoming edges must
// originate here and no instruction may inspect the original stack prefix.
fn conditional(ops: &[Op], other: usize, refs: &[usize]) -> Option<usize> {
    if refs.is_empty() {
        return None;
    }
    let mut pending = alloc::collections::BTreeMap::new();
    pending.insert(other, (0usize, 1usize, false));
    let mut height = Some(0usize);
    for (i, &op) in ops.iter().enumerate() {
        if let Label(l) | Jump(l) | Jz(l) = op {
            if matches!(op, Jz(_)) {
                height = Some(height?.checked_sub(1)?);
            }
            let (expected, edges, defined) =
                pending.entry(l).or_insert((height.unwrap_or(0), 0, false));
            if height.is_some_and(|v| v != *expected) {
                return None;
            }
            if matches!(op, Label(_)) {
                if height.is_none() && *edges == 0 {
                    return None;
                }
                *defined = true;
                height = Some(*expected);
            } else {
                height?;
                *edges += 1;
                if matches!(op, Jump(_)) {
                    height = None;
                }
            }
            if *defined && *edges == refs[l] {
                pending.remove(&l);
            }
        } else {
            let (popped, pushed) = match op {
                Addr(_) | Kst(_) | Local(..) | Func(_) | Global(_) => (0, 1),
                Offset(_) | Load(_) | Cast(..) | Immediate(..) | LeadingZeros | SquareRoot
                | ReadBytes(..) => (1, 1),
                Bin(..) | Select(..) | Store(_) | Copy(_) => (2, 1),
                Direct(_, n, _) => (n as usize, 1),
                Call(n, ..) => (n as usize + 1, 1),
                Pop | Save(..) | Clear(_) => (1, 0),
                Dup => (1, 2),
                Swap => (2, 2),
                Rot => (3, 3),
                Update(..) => (0, 0),
                _ => return None,
            };
            height = Some(height?.checked_sub(popped)? + pushed);
        }
        if pending.is_empty() && height == Some(1) {
            return Some(i + 1);
        }
    }
    None
}

// A local address that survives unchanged below an expression is needed
// only by its final store. Keep the destination on the opcode instead of
// the evaluation stack. An unknown join or volatile store discards the
// proof. Ordinary aliasing of the stored object remains legal.
fn local_stores(f: &mut Function, refs: &[usize]) {
    let mut addresses = Vec::<Option<usize>>::new();
    let mut pc = 0;
    let mut any = false;
    let mut results = Vec::new();
    while pc < f.ops.len() {
        match f.ops[pc] {
            Jz(l)
                if addresses.len() > 1
                    && addresses.iter().any(Option::is_some)
                    && let Some(n) = conditional(&f.ops[pc + 1..], l, refs) =>
            {
                *addresses.last_mut().unwrap() = None;
                pc += n;
            }
            Volatile if matches!(f.ops.get(pc + 1), Some(Load(_))) => {}
            Addr(_) => addresses.push(Some(pc)),
            Kst(_) | Local(..) | Func(_) | Global(_) => addresses.push(None),
            Offset(_) | Load(_) | Cast(..) | Immediate(..) | LeadingZeros | SquareRoot => {
                if let Some(top) = addresses.last_mut() {
                    *top = None;
                }
            }
            Bin(..) | Select(..) => {
                addresses.truncate(addresses.len().saturating_sub(2));
                addresses.push(None);
            }
            Direct(_, n, _) | Call(n, ..) => {
                let args = n as usize + usize::from(matches!(f.ops[pc], Call(..)));
                addresses.truncate(addresses.len().saturating_sub(args));
                addresses.push(None);
            }
            Store(k) => {
                addresses.pop();
                if let Some(Some(pos)) = addresses.pop()
                    && let Addr(slot) = f.ops[pos]
                {
                    f.ops[pos] = slots::REMOVED;
                    f.ops[pc] = Save(slot, k);
                    if f.ops.get(pc + 1) == Some(&Pop) {
                        f.ops[pc + 1] = slots::REMOVED;
                        pc += 1;
                    } else {
                        // A used assignment yields the converted value. Read
                        // the saved type immediately, before any alias can write.
                        results.push(pc);
                        addresses.push(None);
                    }
                    any = true;
                } else {
                    addresses.push(None);
                }
            }
            Pop | Save(..) => {
                addresses.pop();
            }
            Update(..) => {}
            _ => addresses.clear(),
        }
        pc += 1;
    }
    if any {
        let mut used = results.into_iter().peekable();
        let mut out = 0;
        for i in 0..f.ops.len() {
            let op = f.ops[i];
            if op == slots::REMOVED {
                continue;
            }
            f.ops[out] = op;
            out += 1;
            if used.peek() == Some(&i)
                && let Save(slot, k) = op
            {
                used.next();
                // Removing the corresponding address made room for this
                // extra operand. No unread instructions are overwritten.
                debug_assert!(out <= i);
                f.ops[out] = Local(slot, k);
                out += 1;
            }
        }
        f.ops.truncate(out);
    }
}

pub(super) fn opposite(b: B) -> B {
    match b {
        B::Eq => B::Ne,
        B::Ne => B::Eq,
        B::Lt => B::Ge,
        B::Le => B::Gt,
        B::Gt => B::Le,
        B::Ge => B::Lt,
        _ => unreachable!(),
    }
}

// A conditional that selects one of the very operands it just compared
// need not load either operand again. Only match the complete expression:
// no calls, volatile markers, stores or FP conversions are movable.
fn operand(ops: &[Op]) -> bool {
    let [Kst(_) | Local(..) | Addr(_) | Global(_), tail @ ..] = ops else {
        return false;
    };
    tail.iter().all(|op| match *op {
        Load(_) | Offset(_) => true,
        Cast(from, to) => !from.real() && !to.real(),
        Immediate(_, k, _) => !k.real(),
        _ => false,
    })
}
fn selection(before: &[Op], after: &[Op], refs: &[usize]) -> Option<(Op, usize)> {
    let [Bin(b, k), Jz(alt), rest @ ..] = after else {
        return None;
    };
    if k.real() || !b.comparison() || refs[*alt] != 1 {
        return None;
    }
    let n = rest.iter().take(8).position(|op| matches!(op, Jump(_)))?;
    let (yes, rest) = rest.split_at(n);
    let [Jump(join), Label(other), rest @ ..] = rest else {
        return None;
    };
    if other != alt || refs[*join] != 1 {
        return None;
    }
    let m = rest.iter().take(8).position(|op| *op == Label(*join))?;
    let no = &rest[..m];
    if !operand(yes) || !operand(no) {
        return None;
    }
    let pair = |x: &[Op], y: &[Op]| before.strip_suffix(y).is_some_and(|p| p.ends_with(x));
    let condition = if pair(yes, no) {
        *b
    } else if pair(no, yes) {
        opposite(*b)
    } else {
        return None;
    };
    Some((Select(condition, *k), 5 + n + m))
}
fn select_values(f: &mut Function) -> Vec<usize> {
    let mut refs = vec![0usize; f.labels];
    for &op in &f.ops {
        match op {
            Jz(id) | Jump(id) => refs[id] += 1,
            Dispatch(i) => {
                for id in f.tables[i].targets() {
                    refs[id] += 1;
                }
            }
            _ => {}
        }
    }
    let mut out = 0;
    let mut i = 0;
    while i < f.ops.len() {
        if matches!(f.ops[i], Bin(..))
            && let Some((select, n)) = selection(&f.ops[..out], &f.ops[i..], &refs)
        {
            f.ops[out] = select;
            i += n;
        } else {
            f.ops[out] = f.ops[i];
            i += 1;
        }
        out += 1;
    }
    f.ops.truncate(out);
    refs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conditional_requires_a_closed_subgraph_and_a_single_result() {
        // Jz(0) has already consumed the original condition.
        let nested = [
            Kst(1),
            Jz(1),
            Kst(2),
            Jump(2),
            Label(1),
            Kst(3),
            Label(2),
            Jump(3),
            Label(0),
            Kst(4),
            Label(3),
            Store(K::I),
            Pop,
        ];
        assert_eq!(conditional(&nested, 0, &[1, 1, 1, 1]), Some(11));
        assert_eq!(conditional(&nested, 0, &[1, 1, 2, 1]), None);
        let mut broken = nested;
        broken[5] = Pop;
        assert_eq!(conditional(&broken, 0, &[1, 1, 1, 1]), None);
        broken[5] = Update(8, K::I, 1);
        assert_eq!(conditional(&broken, 0, &[1, 1, 1, 1]), None);
    }

    #[test]
    fn reuse_only_unobservable_tail_frames() {
        let mut p = crate::analyze(
            "unsigned step(unsigned n, unsigned a, unsigned b) {
                if (!n) return a+3*b;
                return step(n-1,b,a+n);
            }
            int preserve(int n,int *p) {
                if (!n) return *p;
                return preserve(n-1,&n);
            }
            int grow(int n) {
                if(!n)return 2;
                return grow(n-1)+3;
            }
            int main() {
                return step(7,13,19)+preserve(5,0)+grow(6);
            }",
        )
        .unwrap();
        let expected = p.run().unwrap();
        p.optimize_size_and_calls();
        assert_eq!(p.run().unwrap(), expected);
        for (name, recursive) in [("step", false), ("preserve", true), ("grow", true)] {
            let (id, f) =
                p.0.funcs
                    .iter()
                    .enumerate()
                    .find(|(_, f)| f.name == name)
                    .unwrap();
            assert_eq!(
                f.ops.iter().any(|&op| matches!(op,Direct(c,..) if c==id)),
                recursive,
                "{name}: {:?}",
                f.ops
            );
        }
    }

    #[test]
    fn hoist_only_already_evaluated_operands() {
        let mut p = crate::analyze(
            "
            int min(int *a,int b){return *a<b?*a:b;}
            int guarded(int *p,int t){return t?*p:8;}
            int vol(volatile int *a,int b){return *a>b?*a:b;}
            int main(){int x=3;return min(&x,5)!=3||guarded(0,0)!=8||vol(&x,7)!=7;}
        ",
        )
        .unwrap();
        p.optimize_size_and_calls();
        for (name, select) in [("min", true), ("guarded", false), ("vol", false)] {
            let f = p.0.funcs.iter().find(|f| f.name == name).unwrap();
            assert_eq!(
                f.ops.iter().any(|op| matches!(op, Select(..))),
                select,
                "{name}"
            );
        }
        assert_eq!(p.run().unwrap().0, 0);
    }

    #[test]
    fn only_a_private_induction_value_can_be_replaced() {
        let mut p = crate::analyze(
            "
            long step(long x){for(int i=-3;i<19;i++)x=(x+5)%17;return x;}
            long use_index(long x){for(int i=-3;i<19;i++)x=(x+i)%17;return x;}
            long use_final(long x){int i;for(i=-3;i<19;i++)x=(x+5)%17;return x+i;}
            long skip(long x){for(int i=20;i<19;i++)x=(x+5)%17;return x;}
            int main(){return step(9)!=0||use_index(9)!=4||use_final(9)!=19||skip(9)!=9;}
        ",
        )
        .unwrap();
        let original = p.run().unwrap();
        p.optimize_size_and_calls();
        for (name, private) in [
            ("step", true),
            ("use_index", false),
            ("use_final", false),
            ("skip", false),
        ] {
            let f = p.0.funcs.iter().find(|f| f.name == name).unwrap();
            assert_eq!(
                f.ops.iter().any(|op| matches!(op, Update(_, K::U, -1))),
                private,
                "{name}: {:?}",
                f.ops
            );
        }
        assert_eq!(p.run().unwrap(), original);
        assert_eq!(original.0, 0);
    }

    #[test]
    fn rotated_loop_has_only_a_conditional_back_edge() {
        let mut p = crate::analyze(
            "
            int sum(int *p,int n){int s=0;for(int i=0;i<n;i++){s+=p[i];}return s;}
            int main(){int v[3]={4,5,6};return sum(v,3)!=15 || sum(v,0)!=0;}
        ",
        )
        .unwrap();
        p.optimize_size_and_calls();
        let f = p.0.funcs.iter().find(|f| f.name == "sum").unwrap();
        let mut seen = vec![false; f.labels];
        let mut conditional = 0;
        for &op in &f.ops {
            match op {
                Label(l) => seen[l] = true,
                Jump(l) => assert!(!seen[l]),
                Jz(l) if seen[l] => conditional += 1,
                _ => {}
            }
        }
        assert_eq!(conditional, 1);
        assert!(f.ops.iter().any(|op| matches!(op, Save(..))));
        assert_eq!(p.run().unwrap().0, 0);
    }
}
