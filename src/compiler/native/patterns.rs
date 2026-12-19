//! Structural matching for native optimizations. Each loop consumes the
//! private labels of a structured for-statement, including its back edge.
//! Emitters choose registers, lane counts and instruction encodings.
use super::*;
use crate::compiler::ir::Op;

// A discarded read-modify-write with the address already evaluated.
// The low bits of integer sums, differences and bitwise operations do
// not depend on the extension of a promoted byte or halfword.
pub(super) struct Modify {
    pub disp: i32,
    pub kind: K,
    pub op: B,
    pub rhs: Op,
    pub len: usize,
}
impl Modify {
    pub(super) fn parse(ops: &[Op]) -> Option<Self> {
        let (disp, part) = match ops {
            [Offset(n), tail @ ..] => (i32::try_from(*n).ok()?, tail),
            [Immediate(B::Add, K::L | K::UL, n), tail @ ..] => (*n, tail),
            [Dup, ..] => (0, ops),
            _ => return None,
        };
        let [Dup, Load(kind), rest @ ..] = part else {
            return None;
        };
        let (op, t, rhs, tail) = match *rest {
            [Immediate(op, k, n), ref tail @ ..] => (op, k, Kst(i64::from(n)), tail),
            [v @ Local(_, k), Bin(op, t), ref tail @ ..] if !k.real() => (op, t, v, tail),
            _ => return None,
        };
        let [Store(out), Pop, tail @ ..] = tail else {
            return None;
        };
        if kind != out
            || kind.real()
            || t.real()
            || t.size() < kind.size()
            || !matches!(op, B::Add | B::Sub | B::And | B::Or | B::Xor)
        {
            return None;
        }
        Some(Self {
            disp,
            kind: *kind,
            op,
            rhs,
            len: ops.len() - tail.len(),
        })
    }
}

#[derive(Clone, Copy)]
pub(super) enum Limit {
    Constant(u32),
    Local(usize),
}
impl Limit {
    pub(super) fn possible(self, n: u32) -> bool {
        !matches!(self, Self::Constant(value) if value < n)
    }
}

#[derive(Clone, Copy)]
pub(super) enum Action {
    Fill(u8),
    Count { slot: usize, byte: u8, invert: bool },
}

// C promotes char to int before comparing. A constant outside the
// element's range cannot be narrowed to a byte for a packed comparison.
fn count_byte(ops: &[Op], k: K, slot: usize) -> Option<(Action, &[Op])> {
    let (value, invert, tail) = match ops {
        [Kst(0), Bin(b @ (B::Eq | B::Ne), K::UL), tail @ ..] => (0, *b == B::Ne, tail),
        [
            Cast(from, K::I),
            Kst(n),
            Bin(b @ (B::Eq | B::Ne), K::I),
            tail @ ..,
        ] if *from == k && k.normalize(*n) == *n => (*n as u8, *b == B::Ne, tail),
        _ => return None,
    };
    let [
        Cast(K::I, K::U),
        Bin(B::Add, K::U),
        Store(K::U),
        Pop,
        tail @ ..,
    ] = tail
    else {
        return None;
    };
    Some((
        Action::Count {
            slot,
            byte: value,
            invert,
        },
        tail,
    ))
}
pub(super) struct ByteLoop {
    pub index: usize,
    pub bound: Limit,
    pub base: usize,
    pub stride: Option<usize>,
    pub action: Action,
    pub len: usize,
}
impl ByteLoop {
    pub fn parse(ops: &[Op]) -> Option<Self> {
        let [
            Label(head),
            Local(index, K::U),
            upper,
            Bin(B::Lt, K::U),
            Jz(end),
            Jump(body),
            Label(step),
            rest @ ..,
        ] = ops
        else {
            return None;
        };
        let bound = match upper {
            Kst(n) => Limit::Constant(u32::try_from(*n).ok()?),
            Local(n, K::U) if n != index => Limit::Local(*n),
            _ => return None,
        };
        let (stride, code) = match rest {
            [Update(n, K::U, 1), tail @ ..] if n == index => (None, tail),
            [
                Addr(n),
                Local(value, K::U),
                Local(delta, K::U),
                Bin(B::Add, K::U),
                Store(K::U),
                Pop,
                tail @ ..,
            ] if n == index && value == n && delta != index => (Some(*delta), tail),
            _ => return None,
        };
        let [Jump(back), Label(entry), code @ ..] = code else {
            return None;
        };
        if head != back || body != entry {
            return None;
        }
        let (action, base, tail) = match code {
            [
                Global(base),
                Local(n, K::U),
                Bin(B::Add, K::UL),
                Kst(value),
                Store(K::U8 | K::I8),
                Pop,
                tail @ ..,
            ] if n == index => (Action::Fill(*value as u8), base, tail),
            [
                Addr(sum),
                Local(current, K::U),
                Global(base),
                Local(n, K::U),
                Bin(B::Add, K::UL),
                Load(k @ (K::U8 | K::I8)),
                rest @ ..,
            ] if n == index
                && current == sum
                && sum != index
                && Some(*sum) != stride
                && !matches!(bound,Limit::Local(slot) if slot==*sum) =>
            {
                let (action, tail) = count_byte(rest, *k, *sum)?;
                (action, base, tail)
            }
            _ => return None,
        };
        let [Jump(next), Label(exit), ..] = tail else {
            return None;
        };
        if step != next || exit != end {
            return None;
        }

        Some(Self {
            index: *index,
            base: *base,
            bound,
            stride,
            action,
            len: ops.len() - tail.len() + 1,
        })
    }
}

pub(super) struct Counted<'a> {
    pub index: usize,
    pub kind: K,
    pub bound: i32,
    pub code: &'a [Op],
    pub len: usize,
}
impl<'a> Counted<'a> {
    // Preserve a loop's private labels only when at least one register
    // encoder can use the body. A syntactically counted loop that calls a
    // function, divides, or uses wider locals still benefits from ordinary
    // control-flow layout, liveness, and instruction selection.
    fn supported(mut ops: &[Op], index: usize) -> bool {
        use B::*;
        while let Some((&op, tail)) = ops.split_first() {
            ops = tail;
            match op {
                Addr(s) if s != index => {}
                Local(_, K::U | K::I)
                | Global(_)
                | Dup
                | Load(K::U | K::I)
                | Cast(K::U | K::I, K::U | K::I) => {}
                Kst(x) if (i32::MIN as i64..=u32::MAX as i64).contains(&x) => {}
                Immediate(Add | Sub | Mul | And | Or | Xor | Shl | Shr, K::U | K::I, _)
                | Immediate(Mul, K::L, _) => {}
                Bin(Add | Sub | Mul | And | Or | Xor, K::U | K::I) | Bin(Add, K::UL) => {}
                Bin(cmp, K::I | K::U) if cmp.comparison() => {
                    let Some(sel) = Selection::parse(tail) else {
                        return false;
                    };
                    if sel.dst == index
                        || ![sel.yes, sel.no]
                            .iter()
                            .all(|v| matches!(v, Add | Sub | Mul | And | Or | Xor))
                    {
                        return false;
                    }
                    ops = &tail[sel.len..];
                }
                Store(K::I | K::U) if tail.first() == Some(&Pop) => ops = &tail[1..],
                _ => return false,
            }
        }
        true
    }

    pub fn parse(ops: &'a [Op]) -> Option<Self> {
        let [
            Label(test),
            Local(index, kind @ (K::U | K::I)),
            Kst(bound),
            Bin(B::Lt, k),
            Jz(exit),
            Jump(body),
            Label(step),
            Update(inc, t, 1),
            Jump(head),
            Label(entry),
            rest @ ..,
        ] = ops
        else {
            return None;
        };
        if k != kind || t != kind || test != head || body != entry || inc != index {
            return None;
        }
        let bound = if *kind == K::U {
            u32::try_from(*bound).ok()? as i32
        } else {
            i32::try_from(*bound).ok()?
        };
        let end = rest
            .iter()
            .take(128)
            .position(|op| matches!(op,Label(l) if l==exit))?;
        let [code @ .., Jump(next)] = &rest[..end] else {
            return None;
        };
        if next != step || code.is_empty() || !Self::supported(code, *index) {
            return None;
        }

        Some(Self {
            index: *index,
            kind: *kind,
            bound,
            code,
            len: 10 + end + 1,
        })
    }
}

pub(super) struct Selection {
    pub dst: usize,
    pub rhs: usize,
    pub yes: B,
    pub no: B,
    pub len: usize,
}
impl Selection {
    pub fn parse(ops: &[Op]) -> Option<Self> {
        let [
            Jz(other),
            Addr(dst),
            Local(first, a),
            Local(rhs, b),
            Bin(yes, c),
            Store(d),
            Pop,
            Jump(end),
            Label(alt),
            Addr(out),
            Local(second, e),
            Local(right, f),
            Bin(no, g),
            Store(h),
            Pop,
            Label(done),
            tail @ ..,
        ] = ops
        else {
            return None;
        };
        if other != alt
            || end != done
            || first != dst
            || second != out
            || out != dst
            || rhs != right
            || ![a, b, c, d, e, f, g, h]
                .iter()
                .all(|k| matches!(k, K::U | K::I))
        {
            return None;
        }

        Some(Self {
            dst: *dst,
            rhs: *rhs,
            yes: *yes,
            no: *no,
            len: ops.len() - tail.len(),
        })
    }
}
pub(super) struct Address<'a> {
    pub base: usize,
    pub terms: &'a [Op],
}
impl<'a> Address<'a> {
    fn parse(input: &mut &'a [Op], index: usize, varying: bool) -> Option<Self> {
        let [Global(base), rest @ ..] = *input else {
            return None;
        };
        let mut tail = rest;
        while let [
            Local(n, K::U),
            Immediate(B::Mul, K::L, scale),
            Bin(B::Add, K::UL),
            next @ ..,
        ] = tail
        {
            if *n == index {
                if !varying || *scale != 4 {
                    return None;
                }
                *input = next;
                return Some(Self {
                    base: *base,
                    terms: &rest[..rest.len() - tail.len()],
                });
            }
            tail = next;
        }
        if varying {
            return None;
        }
        *input = tail;
        Some(Self {
            base: *base,
            terms: &rest[..rest.len() - tail.len()],
        })
    }
}
pub(super) enum Scalar<'a> {
    Literal(i32),
    Local(usize),
    Element(Address<'a>),
}
impl<'a> Scalar<'a> {
    fn parse(code: &mut &'a [Op], idx: usize) -> Option<Self> {
        match *code {
            [Kst(v), tail @ ..] => {
                *code = tail;
                Some(Self::Literal(*v as i32))
            }
            [Local(n, K::U | K::I), tail @ ..] if *n != idx => {
                *code = tail;
                Some(Self::Local(*n))
            }
            _ => {
                let addr = Address::parse(code, idx, false)?;
                let [Load(K::U | K::I), tail @ ..] = *code else {
                    return None;
                };
                *code = tail;
                Some(Self::Element(addr))
            }
        }
    }
}

pub(super) struct VectorUpdate<'a> {
    pub out: Address<'a>,
    pub src: Address<'a>,
    pub factor: Scalar<'a>,
    pub op: B,
}
impl<'a> VectorUpdate<'a> {
    pub fn parse(mut code: &'a [Op], idx: usize) -> Option<Self> {
        let out = Address::parse(&mut code, idx, true)?;
        let [Dup, Load(K::U | K::I), rest @ ..] = code else {
            return None;
        };
        let mut tail = rest;
        let factor = Scalar::parse(&mut tail, idx)?;
        let src = Address::parse(&mut tail, idx, true)?;
        let [
            Load(K::U | K::I),
            Bin(B::Mul, K::I | K::U),
            Bin(op, K::I | K::U),
            Store(K::I | K::U),
            Pop,
        ] = tail
        else {
            return None;
        };
        if src.base == out.base || matches!(&factor, Scalar::Element(a) if a.base==out.base) {
            return None;
        }

        if !matches!(op, B::Add | B::Sub | B::Xor | B::And | B::Or) {
            return None;
        }
        Some(Self {
            out,
            src,
            factor,
            op: *op,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn byte_limits_must_be_invariant_and_comparisons_exact() {
        let mut p = crate::analyze(
            "
            signed char a[256];
            unsigned scan(unsigned n, unsigned s) {
                for(unsigned i=0;i<n;i++)s+=a[i]!=-11;
                for(unsigned i=0;i<n;i++)s+=a[i]==245;
                for(unsigned i=0;i<s;i++)s+=a[i]==42;
                return s;
            }
            int main(void){return 0;}
        ",
        )
        .unwrap();
        p.optimize_size_and_calls();
        let ops = &p.0.funcs.iter().find(|f| f.name == "scan").unwrap().ops;
        let mut loops = (0..ops.len()).filter_map(|i| ByteLoop::parse(&ops[i..]));
        let b = loops.next().unwrap();
        assert!(matches!(b.bound, Limit::Local(_)));
        assert!(matches!(
            b.action,
            Action::Count {
                byte: 245,
                invert: true,
                ..
            }
        ));
        assert!(loops.next().is_none());
    }

    #[test]
    fn compound_assignments_reach_loop_lowering() {
        let mut program = crate::analyze(
            "unsigned char a[96]; unsigned b[96];
             int main(int argc, char **argv) {
                 unsigned sum=0, step=argc;
                 for (unsigned j=0;j<96;j+=step) a[j]=1;
                 for (unsigned j=0;j<96;++j) sum += !a[j];
                 for (unsigned j=0;j<96;++j) {
                     unsigned v=b[j];
                     if (v<64) sum+=v; else sum^=v;
                 }
                 return sum;
             }",
        )
        .unwrap();
        program.optimize_size_and_calls();
        let ops = &program.0.funcs[program.0.main].ops;
        let mut stride = false;
        let mut count = false;
        let mut select = false;
        for i in 0..ops.len() {
            if let Some(b) = ByteLoop::parse(&ops[i..]) {
                stride |= b.stride.is_some() && matches!(b.action, Action::Fill(1));
                count |= matches!(b.action, Action::Count { .. });
            }
            if let Some(s) = Selection::parse(&ops[i..]) {
                select |= s.yes == B::Add && s.no == B::Xor;
                assert!(matches!(ops[i + s.len - 1], Label(_)));
                assert!(matches!(ops[i + s.len], Jump(_)));
            }
        }
        assert!(
            stride && count && select,
            "stride {stride}, count {count}, select {select}"
        );
    }
}
