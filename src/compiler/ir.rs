//! Each evaluation slot holds the object's raw bits, extended to 8 bytes.
//! Only explicit casts and C's usual conversions change floating precision.
//! Aggregates use addresses.
mod data;
pub(crate) mod float;
pub(crate) use data::Layout;
mod inline;
mod linear;
use alloc::{string::String, vec, vec::Vec};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum K {
    I8,
    U8,
    I16,
    U16,
    I,
    U,
    L,
    UL,
    F,
    D,
}
impl K {
    pub fn size(self) -> usize {
        use K::*;
        match self {
            I8 | U8 => 1,
            I16 | U16 => 2,
            I | U | F => 4,
            _ => 8,
        }
    }
    pub fn unsigned(self) -> bool {
        matches!(self, Self::U8 | Self::U16 | Self::U | Self::UL)
    }
    pub fn real(self) -> bool {
        matches!(self, Self::F | Self::D)
    }
    pub fn normalize(self, x: i64) -> i64 {
        use K::*;
        match self {
            I8 => x as i8 as i64,
            U8 => x as u8 as i64,
            I16 => x as i16 as i64,
            U16 => x as u16 as i64,
            I => x as i32 as i64,
            U | F => x as u32 as i64,
            _ => x,
        }
    }
    pub fn sign_mask(self) -> i64 {
        if self == K::F { 1 << 31 } else { i64::MIN }
    }
    pub fn as_double(self, x: i64) -> f64 {
        if self == K::F {
            f64::from(f32::from_bits(x as u32))
        } else {
            f64::from_bits(x as u64)
        }
    }
    pub fn cast(self, x: i64, to: K) -> i64 {
        if to == self {
            return self.normalize(x);
        }
        // Preserve NaN payloads even on hosts that canonicalize FP casts.
        // RustCC uses the high 22 payload bits for binary32, including
        // conversions performed during folding and VM execution.
        let bits = x as u64;
        match (self, to) {
            (K::D, K::F) if bits & (u64::MAX >> 1) > 0x7ff0000000000000 => {
                return (((bits >> 32) & 0x80000000) | 0x7fc00000 | ((bits >> 29) & 0x3fffff))
                    as i64;
            }
            (K::F, K::D) if bits & 0x7fffffff > 0x7f800000 => {
                return (((bits & 0x80000000) << 32)
                    | 0x7ff8000000000000
                    | ((bits & 0x3fffff) << 29)) as i64;
            }
            _ => {}
        }
        match to {
            K::F => {
                let v = if self == K::D {
                    f64::from_bits(x as u64) as f32
                } else if self.unsigned() {
                    x as u64 as f32
                } else {
                    x as f32
                };
                i64::from(v.to_bits())
            }
            K::D => {
                let v = if self == K::F {
                    self.as_double(x)
                } else if self.unsigned() {
                    x as u64 as f64
                } else {
                    x as f64
                };
                v.to_bits() as i64
            }
            _ if self.real() => {
                let d = self.as_double(x);
                to.normalize(if to.unsigned() {
                    d as u64 as i64
                } else {
                    d as i64
                })
            }
            _ => to.normalize(x),
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum B {
    Add,
    Sub,
    Mul,
    MulHigh,
    Div,
    Rem,
    And,
    Or,
    Xor,
    Shl,
    Shr,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}
impl B {
    pub fn parse(op: &str) -> Option<Self> {
        use B::*;
        Some(match op {
            "+" => Add,
            "-" => Sub,
            "*" => Mul,
            "/" => Div,
            "%" => Rem,
            "&" => And,
            "|" => Or,
            "^" => Xor,
            "<<" => Shl,
            ">>" => Shr,
            "==" => Eq,
            "!=" => Ne,
            "<" => Lt,
            "<=" => Le,
            ">" => Gt,
            ">=" => Ge,
            _ => return None,
        })
    }
    pub fn comparison(self) -> bool {
        matches!(
            self,
            Self::Eq | Self::Ne | Self::Lt | Self::Le | Self::Gt | Self::Ge
        )
    }
    // Constant expressions must be representable before the instruction
    // selector normalizes a machine result to its storage width.
    pub fn eval_constant(self, k: K, x: i64, y: i64) -> Option<i64> {
        use B::*;
        let v = self.eval(k, x, y)?;
        if k.real() {
            return Some(v);
        }
        if matches!(self, Shl | Shr) && (y as u64) >= (8 * k.size()) as u64 {
            return None;
        }
        if k.unsigned() {
            return Some(v);
        }
        let (a, b) = (i128::from(x), i128::from(y));
        let exact = match self {
            Add => a + b,
            Sub => a - b,
            Mul => a * b,
            Div => a / b,
            Rem if b == -1 && a == -(1i128 << (k.size() * 8 - 1)) => return None,
            Shl if a < 0 => return None,
            Shl => a << b,
            _ => return Some(v),
        };
        (exact == i128::from(v)).then_some(v)
    }
    pub fn eval(self, k: K, x: i64, y: i64) -> Option<i64> {
        use B::*;
        macro_rules! floating {
            ($t:ty, $word:ty) => {{
                let (a, b) = (<$t>::from_bits(x as $word), <$t>::from_bits(y as $word));
                Some(match self {
                    Add => (a + b).to_bits() as i64,
                    Sub => (a - b).to_bits() as i64,
                    Mul => (a * b).to_bits() as i64,
                    Div => (a / b).to_bits() as i64,
                    Eq => i64::from(a == b),
                    Ne => i64::from(a != b),
                    Lt => i64::from(a < b),
                    Le => i64::from(a <= b),
                    Gt => i64::from(a > b),
                    Ge => i64::from(a >= b),
                    _ => return None,
                })
            }};
        }
        match k {
            K::F => return floating!(f32, u32),
            K::D => return floating!(f64, u64),
            _ => {}
        }
        let (a, b) = (x as u64, y as u64);
        let unsigned = k.unsigned();
        let less = if unsigned { a < b } else { x < y };
        Some(k.normalize(match self {
            Add => x.wrapping_add(y),
            Sub => x.wrapping_sub(y),
            Mul => x.wrapping_mul(y),
            MulHigh => ((u128::from(a) * u128::from(b)) >> 64) as i64,
            Div if unsigned => a.checked_div(b)? as i64,
            Rem if unsigned => a.checked_rem(b)? as i64,
            Div => x.checked_div(y)?,
            Rem => x.checked_rem(y)?,
            Shl => x.wrapping_shl(y as u32),
            Shr if unsigned => a.wrapping_shr(y as u32) as i64,
            Shr => x.wrapping_shr(y as u32),
            And => x & y,
            Or => x | y,
            Xor => x ^ y,
            Eq => i64::from(x == y),
            Ne => i64::from(x != y),
            Lt => i64::from(less),
            Ge => i64::from(!less),
            Gt => i64::from(!less && x != y),
            Le => i64::from(less || x == y),
        }))
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sys {
    Thread,
    Parallel,
    Spawn,
    ThreadExit,
    Yield,
    Context,
    Scheduler,
    WaitThread,
    Now,
    Resolution,
    Sleep,
    GetFp,
    SetFp,
    Read,
    Write,
    Open,
    Close,
    Seek,
    Terminal,
    Delete,
    Rename,
    Clock,
    Env,
    Time,
    Exit,
    Heap,
    HeapExtent,
    Map,
    Unmap,
    Shell,
    Save,
    Restore,
    Argv,
    Argc,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum A {
    Load(K),
    Store(K),
    Exchange(K),
    Compare(K),
    FetchAdd(K, bool),
    Lock,
    Unlock,
    Fence,
    CompilerFence,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bytes {
    Copy,
    Move,
    Fill,
    Compare,
    Find,
    Length,
}
// The stronger C23 property implies the weaker one. Keeping the
// property on each call preserves its lexical scope, also through pointers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Property {
    #[default]
    Ordinary,
    Reproducible,
    Unsequenced,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    // Marks a volatile access. It has no machine instruction of its own,
    // but keeps loads/stores visible to every pattern-based optimization.
    Volatile,
    Memory(Bytes),
    Atomic(A),
    ThreadLocal,
    // Pop imaginary and real values. Return a pointer to the two
    // consecutive components in the destination slot.
    Pair(K, usize),
    Kst(i64),
    LeadingZeros,
    SquareRoot,
    Addr(usize),
    Global(usize),
    Func(usize),
    Load(K),
    // An unaligned, unsigned integer assembled from adjacent bytes.
    // The second operand selects big-endian order.
    ReadBytes(K, bool),
    // Consume an address and value. Write exactly K::size bytes.
    WriteBytes(K, bool),
    // Discarded assignment to a field at a fixed byte displacement.
    StoreAt(K, i32),
    Store(K),
    // Pop a value and write it directly to a frame slot.
    Save(usize, K),
    // Consume x and y, select x when x op y, otherwise y.
    Select(B, K),
    Copy(usize),
    Clear(usize),
    StackAlloc(usize),
    StackFree(usize),
    ZeroVla(usize),
    Dup,
    Pop,
    Swap,
    Rot,
    Cast(K, K),
    Bin(B, K),
    Immediate(B, K, i32),
    Update(usize, K, i32),
    Offset(i64),
    Local(usize, K),
    Dispatch(usize),
    Jump(usize),
    Jz(usize),
    Label(usize),
    // The last field marks a fixed prototype with no hidden result pointer.
    Call(u32, Property, bool),
    Direct(usize, u32, Property),
    Ret,
    RetCopy(usize),
    Va,
    Trap(Sys),
}
impl Op {
    pub fn direct(id: usize, argc: u32) -> Self {
        Self::Direct(id, argc, Property::Ordinary)
    }
    // Only two immediately consecutive calls with identical immutable
    // inputs can be coalesced here. A discarded first call still has to
    // execute: neither property guarantees termination.
    fn repeated(self, code: &[Self]) -> Option<usize> {
        use Op::*;
        let n = match self {
            Direct(_, n, p) if p != Property::Ordinary => n as usize,
            Call(n, p, _) if p != Property::Ordinary => n as usize + 1,
            _ => return None,
        };
        let (prior, inputs) = code.split_at_checked(code.len().checked_sub(n)?)?;
        let (call, args) = prior.split_last()?;
        (*call == self
            && args.ends_with(inputs)
            && inputs.iter().all(|op| matches!(op, Kst(_) | Local(..))))
        .then_some(n)
    }
}
// The opcode and its operands fit two machine words, including direct calls.
const _: () = assert!(size_of::<Op>() <= 16);
#[derive(Debug)]
pub struct JumpTable {
    // The producer's entire value range is represented in the table.
    pub covered: bool,
    pub low: i64,
    pub labels: Vec<usize>,
    pub fallback: usize,
}
impl JumpTable {
    pub fn dense(cases: &[(i64, usize)], fallback: usize) -> Option<Self> {
        if cases.len() < 5 {
            return None;
        }
        let low = cases[0].0;
        let span = cases.last()?.0.abs_diff(low);
        if span >= 2 * cases.len() as u64 {
            return None;
        }
        let mut labels = vec![fallback; span as usize + 1];
        for &(key, id) in cases {
            labels[(key - low) as usize] = id;
        }
        Some(Self {
            covered: false,
            low,
            labels,
            fallback,
        })
    }
    pub fn target(&self, x: i64) -> usize {
        let offset = x.wrapping_sub(self.low) as u64;
        usize::try_from(offset)
            .ok()
            .and_then(|i| self.labels.get(i))
            .copied()
            .unwrap_or(self.fallback)
    }
    pub fn targets(&self) -> impl Iterator<Item = usize> + '_ {
        self.labels
            .iter()
            .copied()
            .chain(core::iter::once(self.fallback))
    }
}
#[derive(Default, Debug)]
pub struct Function {
    pub tables: Vec<JumpTable>,
    pub name: String,
    // Each formal occupies one argument word. Preserve its actual load type
    // so inlining cannot erase a narrow access to a wider parameter.
    pub params: alloc::boxed::Box<[K]>,
    pub variadic: bool,
    pub returns_record: bool,
    pub frame: usize,
    pub round_slot: usize,
    pub aligned: Vec<(usize, usize)>,
    pub labels: usize,
    pub volatile: bool,
    pub runtime: bool,
    pub ops: Vec<Op>,
}
impl Function {
    pub fn slot(&mut self, n: usize) -> usize {
        self.frame += n.max(1).next_multiple_of(8);
        self.frame
    }
    pub fn label(&mut self) -> usize {
        let n = self.labels;
        self.labels += 1;
        n
    }
    pub fn optimize(&mut self) {
        use Op::*;
        let mut out = Vec::with_capacity(self.ops.len());
        for op in core::mem::take(&mut self.ops) {
            match (op, out.as_slice()) {
                (Direct(..) | Call(..), prev)
                    if !self.volatile
                        && let Some(n) = op.repeated(prev) =>
                {
                    out.truncate(out.len() - n);
                    out.push(Dup);
                }
                (LeadingZeros, [.., Kst(x)]) => {
                    let zeros = x.leading_zeros();
                    out.pop();
                    out.push(Kst(i64::from(zeros)));
                }
                // A same-width signedness change can use the extending
                // load itself. Volatile accesses must keep their width.
                // Inlining consumes the parameter loads themselves, so an
                // explicit conversion of an argument must stay in its body.
                (Cast(a, b), [.., Local(slot, k)])
                    if *slot > self.params.len() * 8
                        && *k == a
                        && !a.real()
                        && !b.real()
                        && a.size() == b.size() =>
                {
                    let v = Local(*slot, b);
                    out.pop();
                    out.push(v);
                }
                (Cast(a, b), [.., Load(k)])
                    if *k == a && !a.real() && !b.real() && a.size() == b.size() =>
                {
                    out.pop();
                    out.push(Load(b));
                }
                (Cast(a, b), [.., Kst(x)]) => {
                    let v = a.cast(*x, b);
                    out.pop();
                    out.push(Kst(v));
                }
                (Bin(b, k), [.., Kst(x), Kst(y)]) if let Some(v) = b.eval(k, *x, *y) => {
                    out.truncate(out.len() - 2);
                    out.push(Kst(v));
                }
                (Bin(test, kind), code @ [.., Bin(..), Kst(_)])
                    if let Some(op) = combined_order(code, test, kind) =>
                {
                    out.truncate(out.len() - 6);
                    out.push(op);
                }
                (Load(k), [.., Addr(n)]) => {
                    let v = Local(*n, k);
                    out.pop();
                    out.push(v);
                }
                (Offset(0), _) => {}
                (Offset(n), [.., Offset(m)]) => {
                    let d = m.wrapping_add(n);
                    out.pop();
                    out.push(Offset(d));
                }
                (Pop, [.., Kst(_) | Addr(_) | Global(_) | Func(_)]) => {
                    out.pop();
                }
                (Dispatch(i), [.., Kst(x)]) => {
                    let dest = self.tables[i].target(*x);
                    out.pop();
                    out.push(Jump(dest));
                }
                (Jz(l), [.., Kst(x)]) => {
                    let jump = *x == 0;
                    out.pop();
                    if jump {
                        out.push(Jump(l));
                    }
                }
                _ => out.push(op),
            }
        }
        if self.labels != 0 {
            self.fold_conditions(&mut out);
        }
        // A second pass keeps full constant folding and inlining available
        // before specializing arithmetic and discarded local increments.
        let mut input = out.as_slice();
        let mut code = Vec::with_capacity(input.len());
        while !input.is_empty() {
            match input {
                [
                    Addr(n),
                    Dup,
                    Load(k),
                    Dup,
                    Rot,
                    Swap,
                    Kst(step),
                    Bin(b, t),
                    Store(dst),
                    Pop,
                    Pop,
                    rest @ ..,
                ]
                | [
                    Addr(n),
                    Dup,
                    Load(k),
                    Kst(step),
                    Bin(b, t),
                    Store(dst),
                    Pop,
                    rest @ ..,
                ] if k == t
                    && t == dst
                    && !k.real()
                    && matches!(b, B::Add | B::Sub)
                    && let Ok(delta) = i32::try_from(if *b == B::Add {
                        *step
                    } else {
                        step.wrapping_neg()
                    }) =>
                {
                    code.push(Update(*n, *k, delta));
                    input = rest;
                }
                [
                    Addr(n),
                    Dup,
                    Load(k),
                    Dup,
                    Rot,
                    Swap,
                    Kst(step),
                    Bin(b, t),
                    Store(dst),
                    Pop,
                    rest @ ..,
                ] if k == t
                    && t == dst
                    && !k.real()
                    && matches!(b, B::Add | B::Sub)
                    && let Ok(delta) = i32::try_from(if *b == B::Add {
                        *step
                    } else {
                        step.wrapping_neg()
                    }) =>
                {
                    // Postfix use keeps the old value. Use the same update
                    // instruction as a discarded prefix expression.
                    code.push(Local(*n, *k));
                    code.push(Update(*n, *k, delta));
                    input = rest;
                }
                [
                    Dup,
                    Rot,
                    Swap,
                    Kst(step),
                    Bin(b, t),
                    Store(dst),
                    Pop,
                    Pop,
                    rest @ ..,
                ] if t == dst
                    && !t.real()
                    && matches!(b, B::Add | B::Sub)
                    && let Ok(delta) = i32::try_from(*step) =>
                {
                    // A discarded postfix on an indirect lvalue needs
                    // exactly one read and one write, with no rotated copy.
                    code.extend([Immediate(*b, *t, delta), Store(*t), Pop]);
                    input = rest;
                }
                // The duplicated address in a compound assignment is
                // needed for the store only. Read the value directly.
                [Addr(slot), Dup, Load(k), rest @ ..] => {
                    code.push(Addr(*slot));
                    code.push(Local(*slot, *k));
                    input = rest;
                }
                [Kst(x), Bin(b, k), rest @ ..]
                    if !k.real()
                        && matches!(
                            b,
                            B::Add | B::Sub | B::Mul | B::And | B::Or | B::Xor | B::Shl | B::Shr
                        )
                        && let Ok(n) = i32::try_from(*x) =>
                {
                    code.push(Immediate(*b, *k, n));
                    input = rest;
                }
                [op, rest @ ..] => {
                    code.push(*op);
                    input = rest;
                }
                [] => break,
            }
        }
        self.ops = code;
        self.remove_unreachable();
        if !self.volatile {
            self.fold_recurrences();
        }
    }
    // A short-circuit expression normally materializes a boolean value at
    // its join. If the only consumer tests that value, route each edge
    // directly to the corresponding successor. Work backwards for chains,
    // preserving left-to-right evaluation and every side effect.
    fn fold_conditions(&self, code: &mut Vec<Op>) {
        use Op::*;
        let mut references = vec![0usize; self.labels];
        for &op in code.iter() {
            if let Jump(l) | Jz(l) = op {
                references[l] += 1;
            }
        }
        let mut aliases: Vec<_> = (0..self.labels).collect();
        let mut rev = Vec::with_capacity(code.len());
        while let Some(op) = code.pop() {
            let Jz(target) = op else {
                rev.push(op);
                continue;
            };
            let mut inverted = false;
            loop {
                if let [.., Kst(0), Bin(b @ (B::Eq | B::Ne), K::UL)] = **code {
                    inverted ^= b == B::Eq;
                    code.truncate(code.len() - 2);
                    continue;
                }
                let [
                    ..,
                    Kst(0),
                    Bin(B::Ne, K::UL),
                    Jump(to),
                    Label(short),
                    Kst(x),
                    Label(end),
                ] = **code
                else {
                    break;
                };
                if to != end || references[end] != 1 || target == short {
                    break;
                }
                if (x == 0) ^ inverted {
                    aliases[short] = target;
                } else {
                    rev.push(Label(short));
                }
                code.truncate(code.len() - 6);
            }
            rev.push(Jz(target));
            if inverted {
                rev.push(Bin(B::Eq, K::UL));
                rev.push(Kst(0));
            }
        }
        for mut op in rev.into_iter().rev() {
            if let Jump(l) | Jz(l) = &mut op {
                while *l != aliases[*l] {
                    *l = aliases[*l];
                }
            }
            code.push(op);
        }
    }
    // Find reachable instructions after folding constant conditions. A
    // backwards goto or switch dispatch can revive a block after a return.
    pub(super) fn remove_unreachable(&mut self) {
        use Op::*;
        if self.labels == 0 {
            if let Some(end) = self
                .ops
                .iter()
                .position(|op| matches!(op, Ret | RetCopy(_)))
            {
                self.ops.truncate(end + 1);
            }
            return;
        }
        let mut offsets = vec![self.ops.len(); self.labels];
        for (i, op) in self.ops.iter().enumerate() {
            if let Label(id) = *op {
                offsets[id] = i;
            }
        }
        let mut live = vec![false; self.ops.len()];
        let mut work = vec![0];
        while let Some(mut pc) = work.pop() {
            while pc < live.len() && !live[pc] {
                live[pc] = true;
                match self.ops[pc] {
                    Ret | RetCopy(_) => break,
                    Jump(id) => {
                        pc = offsets[id];
                        continue;
                    }
                    Dispatch(t) => {
                        work.extend(self.tables[t].targets().map(|l| offsets[l]));
                        break;
                    }
                    Jz(id) => work.push(offsets[id]),
                    _ => {}
                }
                pc += 1;
            }
        }
        // Skip jumps whose target follows immediately in the live code.
        let mut next = self.ops.len();
        for (i, op) in self.ops.iter().enumerate().rev() {
            if !live[i] {
                continue;
            }
            if let Jump(id) = *op
                && next == offsets[id]
            {
                live[i] = false;
            } else {
                next = i;
            }
        }
        let mut reachable = live.into_iter();
        self.ops.retain(|_| reachable.next().unwrap());
    }
    // For a fixed trip count, exponentiate an unsigned affine recurrence
    // modulo 2^32. Only straight-line loop bodies with distinct local slots
    // are eligible. Preserve the induction variable's final value.
    fn fold_recurrences(&mut self) {
        use Op::*;
        let mut i = 0;
        while i + 19 <= self.ops.len() {
            let start = i;
            i += 1;
            let [
                Addr(index),
                Kst(lo),
                Store(K::U),
                Pop,
                Label(head),
                Local(test, K::U),
                Kst(hi),
                Bin(B::Lt, K::U),
                Jz(end),
                Jump(body),
                Label(step),
                Update(inc, K::U, 1),
                Jump(back),
                Label(entry),
                Addr(dst),
                Local(src, K::U),
                rest @ ..,
            ] = &self.ops[start..]
            else {
                continue;
            };
            if index != test
                || inc != index
                || head != back
                || entry != body
                || dst != src
                || dst == index
                || lo >= hi
                || *lo < 0
                || *hi > u32::MAX as i64
            {
                continue;
            }
            let (mut a, mut b) = (1u32, 0u32);
            let mut len = 0;
            for op in rest {
                match *op {
                    Immediate(B::Add, K::U, x) => b = b.wrapping_add(x as u32),
                    Immediate(B::Sub, K::U, x) => b = b.wrapping_sub(x as u32),
                    Immediate(B::Mul, K::U, x) => {
                        a = a.wrapping_mul(x as u32);
                        b = b.wrapping_mul(x as u32);
                    }
                    _ => break,
                }
                len += 1;
            }
            let [Store(K::U), Pop, Jump(next), Label(exit), ..] = &rest[len..] else {
                continue;
            };
            if next != step || exit != end {
                continue;
            }
            let mut n = hi - lo;
            let (mut mul, mut add) = (1u32, 0u32);
            while n != 0 {
                if n & 1 != 0 {
                    mul = mul.wrapping_mul(a);
                    add = add.wrapping_mul(a).wrapping_add(b);
                }
                b = b.wrapping_mul(a.wrapping_add(1));
                a = a.wrapping_mul(a);
                n >>= 1;
            }
            let replacement = [
                Addr(*dst),
                Local(*dst, K::U),
                Immediate(B::Mul, K::U, mul as i32),
                Immediate(B::Add, K::U, add as i32),
                Store(K::U),
                Pop,
                Addr(*index),
                Kst(*hi),
                Store(K::U),
                Pop,
                Label(*exit),
            ];
            self.ops.splice(start..start + 20 + len, replacement);
            i = start + replacement.len();
        }
    }
}
#[derive(Debug)]
pub struct Module {
    pub funcs: Vec<Function>,
    pub data: Vec<u8>,
    pub zero_size: usize,
    pub zero_align: usize,
    pub main: usize,
    pub finish: Option<usize>,
    pub warnings: Vec<crate::Diagnostic>,
}
impl Default for Module {
    fn default() -> Self {
        Self {
            funcs: vec![Function {
                name: "__init".into(),
                ..Function::default()
            }],
            data: vec![0; 8],
            zero_size: 8,
            zero_align: 16,
            main: 0,
            finish: None,
            warnings: Vec::new(),
        }
    }
}
// Integer comparisons of the same two stable operands can observe
// exactly three orderings. Evaluate the expression in each ordering
// and replace it with a single predicate, including after inlining a
// three-way comparison. Floating point also has unordered operands.
fn combined_order(ops: &[Op], test: B, kind: K) -> Option<Op> {
    use Op::*;
    let [
        ..,
        a,
        b,
        Bin(first, k),
        x,
        y,
        Bin(second, t),
        Bin(combine, width),
        Kst(rhs),
    ] = *ops
    else {
        return None;
    };
    if k != t
        || k.real()
        || kind.real()
        || !test.comparison()
        || !first.comparison()
        || !second.comparison()
        || !matches!(combine, B::Sub | B::Add | B::And | B::Or | B::Xor)
        || !matches!(width, K::I | K::U | K::L | K::UL)
        || !matches!(a, Local(..) | Kst(_))
        || !matches!(b, Local(..) | Kst(_))
    {
        return None;
    }
    let reversed = if (a, b) == (x, y) {
        false
    } else if (a, b) == (y, x) {
        true
    } else {
        return None;
    };
    let check = |a, b| {
        let lhs = first.eval(k, a, b)?;
        let other = if reversed {
            second.eval(k, b, a)
        } else {
            second.eval(k, a, b)
        }?;
        test.eval(kind, combine.eval(width, lhs, other)?, rhs)
    };
    let op = match (check(0, 1)?, check(0, 0)?, check(1, 0)?) {
        (1, 0, 0) => B::Lt,
        (1, 1, 0) => B::Le,
        (0, 1, 0) => B::Eq,
        (1, 0, 1) => B::Ne,
        (0, 1, 1) => B::Ge,
        (0, 0, 1) => B::Gt,
        _ => return None,
    };
    Some(Bin(op, k))
}

// An address may reach an indirect call through a parameter even when
// the callee was unknown at parse time. Track only function designators
// still present on the current block's stack, never a PHI or memory load.
fn resolve_callbacks(f: &mut Function, targets: &mut [bool]) -> bool {
    use Op::*;
    if !f.ops.iter().any(|op| matches!(op, Call(..))) {
        return false;
    }
    let mut values = Vec::new();
    let mut changed = false;
    for i in 0..f.ops.len() {
        let op = f.ops[i];
        let (pop, push) = match op {
            Func(id) => {
                values.push(Some((i, id)));
                continue;
            }
            Kst(_) | Local(..) | Global(_) | Addr(_) => (0, true),
            Load(_) | Cast(..) | Immediate(..) | Offset(_) | LeadingZeros | SquareRoot => (1, true),
            Bin(..) | Store(_) | Copy(_) => (2, true),
            Save(..) | Clear(_) | Pop => (1, false),
            Volatile | Update(..) => continue,
            Direct(_, n, _) => (n as usize, true),
            Call(n, property, _) => {
                let need = n as usize + 1;
                if let Some(at) = values.len().checked_sub(need)
                    && let Some((pos, id)) = values[at]
                {
                    f.ops[pos] = Addr(0);
                    f.ops[i] = Direct(id, n, property);
                    targets[id] = true;
                    changed = true;
                }
                (need, true)
            }
            _ => {
                values.clear();
                continue;
            }
        };
        values.truncate(values.len().saturating_sub(pop));
        if push {
            values.push(None);
        }
    }
    if changed {
        f.ops.retain(|&op| op != Addr(0));
    }
    changed
}

impl Module {
    /// Propagate constants and symbolic addresses common to every call to a function in a
    /// complete program. An address-taken function may be reached by a
    /// callback. An address-taken parameter may be overwritten through an
    /// alias. Neither is eligible. Retain the argument evaluation and ABI.
    pub fn propagate_arguments(&mut self) {
        let mut targets = vec![false; self.funcs.len()];
        // Forwarded callbacks can expose another layer of direct calls.
        // Bound the amount of work for deeply nested forwarding chains.
        for _ in 0..4 {
            let (forwarded, direct) = self.propagate_once(&mut targets);
            if direct {
                self.inline_targets(Some(&targets));
                targets.fill(false);
            }
            if !forwarded {
                break;
            }
        }
    }
    fn propagate_once(&mut self, targets: &mut [bool]) -> (bool, bool) {
        use Op::*;
        let mut callers: Vec<Option<Vec<Option<Op>>>> = vec![None; self.funcs.len()];
        for f in &self.funcs {
            for (i, &op) in f.ops.iter().enumerate() {
                let (id, n) = match op {
                    Func(id) => {
                        callers[id] = Some(Vec::new());
                        continue;
                    }
                    Direct(id, n, _) if n != 0 => (id, n as usize),
                    _ => continue,
                };
                let callee = &self.funcs[id];
                if n != callee.params.len()
                    || callee.variadic
                    || callee.returns_record
                    || callee.volatile
                    || id == self.main
                    || id == 0
                    || self.finish == Some(id)
                {
                    callers[id] = Some(Vec::new());
                    continue;
                }
                let first = callers[id].is_none();
                let candidates = callers[id].get_or_insert_with(|| vec![None; n]);
                // A label, call or nontrivial expression ends the known
                // suffix. Never infer an argument across a control-flow join.
                let mut before = f.ops[..i].iter().rev();
                let mut known = true;
                for arg in candidates.iter_mut().rev() {
                    let literal = if known {
                        match before.next() {
                            Some(&op @ (Kst(_) | Func(_) | Global(_))) => Some(op),
                            Some(Addr(_) | Local(..)) => None,
                            _ => {
                                known = false;
                                None
                            }
                        }
                    } else {
                        None
                    };
                    if first || *arg != literal {
                        *arg = if first { literal } else { None };
                    }
                }
            }
        }
        let mut forwarded = false;
        let mut direct = false;
        for (f, entry) in self.funcs.iter_mut().zip(callers) {
            let Some(mut args) = entry else { continue };
            // Keep byte primitives identifiable until the caller's
            // length and fill value have both been propagated.
            if args.iter().all(Option::is_none)
                || f.runtime && matches!(f.ops.as_slice(), [.., Memory(_), Ret])
            {
                continue;
            }
            for &op in &f.ops {
                if let Addr(slot) | Save(slot, _) | Update(slot, _, _) = op
                    && slot > 0
                    && slot <= 8 * f.params.len()
                {
                    args[(slot - 1) / 8] = None;
                }
            }
            let mut changed = false;
            for op in &mut f.ops {
                if let Local(slot, k) = *op
                    && slot > 0
                    && slot <= 8 * f.params.len()
                    && slot % 8 == 0
                    && let Some(value) = args[slot / 8 - 1]
                {
                    *op = match value {
                        Kst(n) => Kst(k.normalize(n)),
                        Func(_) if !k.real() && k.size() == 8 => {
                            forwarded = true;
                            value
                        }
                        Global(_) if !k.real() && k.size() == 8 => value,
                        _ => continue,
                    };
                    changed = true;
                }
            }
            if changed {
                if forwarded {
                    direct |= resolve_callbacks(f, targets);
                }
                f.optimize();
            }
        }
        (forwarded, direct)
    }
    /// Reuse results for branching, pure integer recursion. A full-width key
    /// and a separate valid bit handle collisions and a zero first argument.
    /// No volatile access, loads through pointers, stores, non-self calls,
    /// floating environment or other process state is allowed in the proof.
    pub fn memoize_recursion(&mut self) {
        use Op::*;
        // The memo table is shared static storage. Do not introduce
        // unsynchronized writes into otherwise pure threaded code.
        if self
            .funcs
            .iter()
            .any(|f| f.runtime && f.name == "thrd_create")
        {
            return;
        }
        const LINES: usize = 64;
        let zero = self.zero_base();
        for (id, f) in self.funcs.iter_mut().enumerate() {
            if f.params.len() != 1 || f.volatile || f.ops.len() > 256 {
                continue;
            }
            let mut recursive = 0;
            if !f.ops.iter().all(|op| match *op {
                Kst(_) | Label(_) | Jump(_) | Jz(_) | Ret | Dup | Swap | Rot | Pop => true,
                Local(8, k) | Immediate(_, k, _) | Bin(_, k) => !k.real(),
                Cast(a, b) => !a.real() && !b.real(),
                Direct(callee, 1, _) if callee == id => {
                    recursive += 1;
                    true
                }
                _ => false,
            }) || recursive < 2
            {
                continue;
            }
            let base = (zero + self.zero_size).next_multiple_of(8);
            self.zero_size = base - zero + LINES * 24;
            let address = [
                Global(base),
                Local(8, K::UL),
                Immediate(B::And, K::UL, LINES as i32 - 1),
                Immediate(B::Mul, K::UL, 24),
                Bin(B::Add, K::UL),
            ];
            let miss = f.label();
            let original = core::mem::take(&mut f.ops);
            f.ops.extend(address);
            f.ops.extend([
                Dup,
                Load(K::UL),
                Jz(miss),
                Dup,
                Offset(8),
                Load(K::UL),
                Local(8, K::UL),
                Bin(B::Eq, K::UL),
                Jz(miss),
                Offset(16),
                Load(K::UL),
                Ret,
                Label(miss),
                Pop,
            ]);
            for op in original {
                if matches!(op, Ret) {
                    f.ops.extend(address);
                    f.ops.extend([
                        Dup,
                        Offset(8),
                        Local(8, K::UL),
                        Store(K::UL),
                        Pop,
                        Dup,
                        Kst(1),
                        Store(K::UL),
                        Pop,
                        Offset(16),
                        Swap,
                        Store(K::UL),
                    ]);
                }
                f.ops.push(op);
            }
        }
    }
    pub fn zero_base(&self) -> usize {
        self.data.len().next_multiple_of(self.zero_align)
    }
    pub fn memory_size(&self) -> usize {
        self.zero_base() + self.zero_size
    }
    pub fn layout(&mut self, layout: &mut Layout) {
        layout.place(self);
        // Keep zero-filled storage virtual until execution. Encoding a large
        // array must not allocate that array in the compiler's address space.
        let base = self.zero_base();
        for f in &mut self.funcs {
            if f.aligned.is_empty() {
                continue;
            }
            // The stack ABI guarantees eight-byte alignment even through
            // indirect and variadic calls. Round within the reserved slot,
            // keeping both the caller frame and the original stack intact.
            let slots = core::mem::take(&mut f.aligned);
            let mut ops = Vec::with_capacity(f.ops.len() + slots.len() * 2);
            for op in core::mem::take(&mut f.ops) {
                ops.push(op);
                if let Op::Addr(pos) = op
                    && let Ok(i) = slots.binary_search_by_key(&pos, |p| p.0)
                {
                    let a = slots[i].1 as i32;
                    ops.extend([
                        Op::Immediate(B::Add, K::UL, a - 1),
                        Op::Immediate(B::And, K::UL, -a),
                    ]);
                }
            }
            f.ops = ops;
        }
        for op in self.funcs.iter_mut().flat_map(|f| &mut f.ops) {
            if let Op::Global(p) = op {
                *p = layout.address(*p, base);
            }
        }
    }
    // Tagged literal references are resolved once all zero-filled objects
    // and literal bytes are known, before optimization or relocation.
    pub fn data(&mut self, bytes: &[u8]) -> usize {
        let base = self.data.len().next_multiple_of(8);
        self.data.resize(base, 0);
        self.data.extend_from_slice(bytes);
        !base
    }
}

#[cfg(test)]
#[test]
fn volatile_accesses_survive_optimization() {
    let mut p = crate::analyze(
        "
        struct State { volatile unsigned ready; int data; };
        volatile int status;
        int poll(struct State *s){status;status;s->ready=status;return s->ready;}
        int plain(int k){return k*3;}
        int main(){struct State s={0};return poll(&s)||plain(1)!=3;}
    ",
    )
    .unwrap();
    p.optimize_size_and_calls();
    let f = |name: &str| p.0.funcs.iter().find(|f| f.name == name).unwrap();
    assert!(!f("plain").volatile);
    let ops = &f("poll").ops;
    let access = ops
        .windows(2)
        .filter(|w| matches!(w, [Op::Volatile, Op::Load(_) | Op::Store(_)]));
    assert_eq!(access.count(), 5);
}

#[cfg(test)]
mod tests {
    use super::Op::{Call, Direct};
    use crate::{Program, analyze};
    use alloc::format;
    fn calls(p: &Program) -> usize {
        p.0.funcs[p.0.main]
            .ops
            .iter()
            .filter(|op| matches!(op, Direct(..) | Call(..)))
            .count()
    }
    #[test]
    fn repeatable_calls() {
        for (definitions, body, before, after) in [
            (
                "typedef int F(int);F [[unsequenced]] f;int f(int x){return x*x;}",
                "int n=3;return f(n)+f(n);",
                2,
                1,
            ),
            (
                "int f(void)[[reproducible]]{return 4;}",
                "return f()+f();",
                2,
                1,
            ),
            (
                "int f(int x){return x*x;}typedef int F(int)[[reproducible]];",
                "F *p=f;int(*q)(int)=f;auto h=1?q:p;int x=3;return h(x)+h(x);",
                2,
                1,
            ),
            (
                "int f(int x)[[unsequenced]]{return x*x;}",
                "volatile int n=3;return f(n)+f(n);",
                2,
                2,
            ),
            (
                "int f(int x)[[reproducible]]{return x*x;}",
                "return f(2)+f(3);",
                2,
                2,
            ),
            (
                "int c;int arg(void){return ++c;}int f(int x)[[unsequenced]]{return x*x;}",
                "return f(arg())+f(arg());",
                4,
                4,
            ),
            (
                "int f(int *x)[[reproducible]]{return *x;}",
                "int n=3,*p=&n;return f(p)+f(p);",
                2,
                2,
            ),
            (
                "typedef int F(void);F [[reproducible]] f; F g; int g(void){return 1;}",
                "return g()+g();",
                2,
                2,
            ),
            (
                "int f(void)[[unsequenced]]{return 3;}",
                "f();return 0;",
                1,
                1,
            ),
        ] {
            let src = format!("{definitions} int main(void){{{body}}}");
            let mut p = analyze(&src).unwrap();
            assert_eq!(calls(&p), before, "{src}");
            let reference = p.run().unwrap();
            p.optimize();
            assert_eq!(calls(&p), after, "{src}");
            assert_eq!(p.run().unwrap(), reference, "{src}");
        }
    }
}
