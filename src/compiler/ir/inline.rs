//! Bounded IR inlining. Capture already evaluated arguments in reverse
//! stack order. Only constants, addresses and stable scalar reads may be
//! substituted directly into a reordered or repeated use.
use super::{Bytes, Function, K, Module, Op, Op::*};
use alloc::{boxed::Box, vec, vec::Vec};

struct Body {
    params: Box<[K]>,
    code: Box<[Op]>,
    labels: usize,
    on_stack: bool,
    read_only: bool,
    storage: usize,
}

impl Body {
    fn plan(f: &Function, id: usize, uses: usize, exposed: bool) -> Option<Box<Self>> {
        let n = f.params.len();
        let [ops @ .., Ret] = f.ops.as_slice() else {
            return None;
        };
        if uses == 0
            || f.volatile
            || f.returns_record
            || f.variadic
            || f.round_slot != 0
            || ops.len()
                > if uses == 1 {
                    72
                } else if exposed {
                    32
                } else {
                    14
                }
        {
            return None;
        }
        let mut read_only = true;
        let mut storage = 0;
        let mut on_stack = ops.len() >= n;
        for (i, &op) in ops.iter().enumerate() {
            match op {
                Local(pos, _) | Save(pos, _) | Update(pos, ..)
                    if exposed && pos > 8 * n && pos % 8 == 0 =>
                {
                    storage = storage.max(pos - 8 * n);
                    on_stack = false;
                }
                Local(pos, k) => {
                    if pos == 0 || pos % 8 != 0 || f.params.get(pos / 8 - 1) != Some(&k) {
                        return None;
                    }
                    on_stack &= pos == (i + 1) * 8;
                }
                Kst(_) | Func(_) | Global(_) | LeadingZeros | SquareRoot | Load(_) | Bin(..)
                | Cast(..) | Offset(_) | Immediate(..) | Pop | Dup | Swap | Rot => {}
                Label(_) | Jump(_) | Jz(_) | Ret => on_stack = false,
                Memory(b)
                    if f.runtime
                        && b != Bytes::Compare
                        && uses == 1
                        && i == n
                        && ops.len() == n + 1 =>
                {
                    read_only = false
                }
                Store(_) | Call(..) => read_only = false,
                Direct(callee, ..) if callee != id => read_only = false,
                _ => return None,
            }
            if i < n && !matches!(op, Local(..)) {
                on_stack = false;
            }
        }
        let code = if on_stack { &ops[n..] } else { ops };
        // A single-use body replaces the out-of-line copy. At multiple
        // call sites, limit the cost of captures and duplicated branches.
        if uses > 1 && !on_stack && !exposed && code.len() > 10 {
            return None;
        }
        Some(Box::new(Self {
            params: f.params.clone(),
            code: code.into(),
            labels: f.labels,
            on_stack,
            read_only,
            storage,
        }))
    }
}

// Non-escaping argument temporaries are reusable across disjoint call
// sites. A separate slot for each position and type avoids bit reinterpretation.
#[derive(Default)]
struct Context {
    end: usize,
    original_frame: usize,
    args: Vec<Op>,
    slots: Vec<(usize, K, usize)>,
}
impl Context {
    fn append(&mut self, f: &mut Function, op: Op) {
        f.ops[self.end] = op;
        self.end += 1;
    }
    fn expand(&mut self, f: &mut Function, body: &Body) {
        if body.on_stack {
            let end = self.end + body.code.len();
            f.ops[self.end..end].copy_from_slice(&body.code);
            self.end = end;
            return;
        }
        self.args.clear();
        let mut capture = false;
        for (i, &k) in body.params.iter().enumerate().rev() {
            if !capture {
                let simple = match f.ops[..self.end].last().copied() {
                    Some(Kst(x)) => Some(Kst(k.normalize(x))),
                    Some(op @ (Global(_) | Addr(_) | Func(_))) if k.size() == 8 => Some(op),
                    // The preceding expansion can end in a read of its
                    // argument temporary. Capturing an earlier operand of
                    // this call may reuse that slot before the read.
                    Some(op @ Local(slot, ty))
                        if body.read_only && ty == k && slot <= self.original_frame =>
                    {
                        Some(op)
                    }
                    _ => None,
                };
                if let Some(op) = simple {
                    self.end -= 1;
                    self.args.push(op);
                    continue;
                }
                capture = true;
            }
            let pos = if let Some(&(_, _, pos)) =
                self.slots.iter().find(|&&(j, t, _)| j == i && k == t)
            {
                pos
            } else {
                let pos = f.slot(8);
                self.slots.push((i, k, pos));
                pos
            };
            self.append(f, Save(pos, k));
            self.args.push(Local(pos, k));
        }
        let params = 8 * body.params.len();
        let offset = f.frame;
        if body.storage != 0 {
            f.slot(body.storage);
        }
        let start = f.labels;
        f.labels += body.labels;
        let mut end = None;
        for &op in body.code.iter() {
            let op = match op {
                Local(pos, k) if pos > params => Local(offset + (pos - params), k),
                Save(pos, k) => Save(offset + (pos - params), k),
                Update(pos, k, n) => Update(offset + (pos - params), k, n),
                Local(pos, _) => self.args[self.args.len() - pos / 8],
                Label(l) => Label(start + l),
                Jump(l) => Jump(start + l),
                Jz(l) => Jz(start + l),
                Ret => Jump(*end.get_or_insert_with(|| f.label())),
                op => op,
            };
            self.append(f, op);
        }
        if let Some(l) = end {
            self.append(f, Label(l));
        }
    }
}

// Lower fixed-size runtime operations after propagating call arguments.
// Evaluate both addresses once. Copy reads all
// source bytes before writing for this range, including for memmove.
impl Module {
    pub(crate) fn fixed_memory(&mut self) {
        let operations = self
            .funcs
            .iter()
            .map(|f| match f.ops.as_slice() {
                [Local(8, _), Local(16, _), Local(24, _), Memory(op), Ret] if f.runtime => {
                    Some(*op)
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        for f in &mut self.funcs {
            let code = &mut f.ops;
            let mut out = 0;
            let mut input = 0;
            while input < code.len() {
                let i = input;
                input += 1;
                let op = code[i];
                let kind = match op {
                    Direct(id, 3, _) => operations[id],
                    Memory(op) => Some(op),
                    _ => None,
                };
                if let Some(kind) = kind
                    && let [.., Kst(n @ 4..=96)] = code[..out]
                {
                    match kind {
                        Bytes::Copy | Bytes::Move => {
                            code[out - 1] = Copy(n as usize);
                            continue;
                        }
                        Bytes::Fill if out >= 2 && code[out - 2] == Kst(0) => {
                            out -= 2;
                            if matches!(code.get(i + 1), Some(Pop)) {
                                input += 1;
                            } else {
                                code[out] = Dup;
                                out += 1;
                            }
                            code[out] = Clear(n as usize);
                            out += 1;
                            continue;
                        }
                        _ => {}
                    }
                }
                code[out] = op;
                out += 1;
            }
            code.truncate(out);
        }
    }

    pub(crate) fn inline_calls(&mut self) {
        self.inline_targets(None);
    }
    pub(super) fn inline_targets(&mut self, targets: Option<&[bool]>) {
        if let Some(exposed) = targets {
            for (f, &known) in self.funcs.iter_mut().zip(exposed) {
                if known && !f.volatile && f.ops.len() <= 72 {
                    f.lower_local_stores();
                }
            }
        }
        let mut uses = vec![0usize; self.funcs.len()];
        for op in self.funcs.iter().flat_map(|f| &f.ops) {
            if let Direct(id, ..) | Func(id) = *op {
                uses[id] += 1;
            }
        }
        let plans: Vec<_> = self
            .funcs
            .iter()
            .enumerate()
            .map(|(id, f)| {
                if targets.is_none_or(|t| t[id]) {
                    Body::plan(f, id, uses[id], targets.is_some())
                } else {
                    None
                }
            })
            .collect();
        let replacement = |op: &Op| {
            let Direct(id, n, _) = *op else { return None };
            let body = plans[id].as_deref()?;
            (body.params.len() == n as usize).then_some(body)
        };
        for f in &mut self.funcs {
            let Some(first) = f.ops.iter().position(|op| replacement(op).is_some()) else {
                continue;
            };
            // Budget one capture per argument and one join for early returns.
            // Move the suffix to the far end of the same allocation. No
            // expansion can overwrite input which has not been read yet.
            let extra = f.ops[first..]
                .iter()
                .filter_map(replacement)
                .map(|body| {
                    if body.on_stack {
                        body.code.len().saturating_sub(1)
                    } else {
                        body.code.len() + body.params.len()
                    }
                })
                .sum::<usize>();
            let n = f.ops.len();
            f.ops.reserve_exact(extra);
            f.ops.resize(n + extra, Pop);
            f.ops.copy_within(first..n, first + extra);
            let mut context = Context {
                end: first,
                original_frame: f.frame,
                ..Context::default()
            };
            for i in first + extra..f.ops.len() {
                debug_assert!(context.end <= i);
                let op = f.ops[i];
                if let Some(body) = replacement(&op) {
                    context.expand(f, body);
                } else {
                    context.append(f, op);
                }
            }
            f.ops.truncate(context.end);
            f.optimize();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nested_substitutions_capture_arguments_once() {
        let mut p = crate::analyze(
            "
            int calls;
            int next(void){return ++calls;}
            int twice(int x){return x+x;}
            int pick(int a,int b){if(b<3)return a+2*b;return b-a;}
            int main(void){
                int x=twice(next());
                int y=pick(3,next());
                return x!=2||y!=7||calls!=2;
            }
        ",
        )
        .unwrap();
        p.optimize_size_and_calls();
        assert_eq!(p.run().unwrap().0, 0);
        let main = &p.0.funcs[p.0.main];
        assert!(!main.ops.iter().any(
            |op| matches!(op,Direct(id,..) if matches!(p.0.funcs[*id].name.as_str(),"twice"|"pick"))
        ));
    }
}
