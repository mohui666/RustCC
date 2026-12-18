//! Structural matching for native optimizations. Each loop consumes the
//! private labels of a structured for-statement, including its back edge.
//! Emitters choose registers, lane counts and instruction encodings.
use super::*;
use crate::compiler::ir::Op;

pub(super) enum Action {
    Fill(u8),
    CountZero(usize),
}
pub(super) struct ByteLoop {
    pub index: usize,
    pub bound: u32,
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
            Kst(bound),
            Bin(B::Lt, K::U),
            Jz(end),
            Jump(body),
            Label(step),
            rest @ ..,
        ] = ops
        else {
            return None;
        };
        let bound = u32::try_from(*bound).ok()?;
        let (stride, code) = match rest {
            [Update(n, K::U, 1), tail @ ..] if n == index => (None, tail),
            [
                Addr(n),
                Dup,
                Load(K::U),
                Local(delta, K::U),
                Bin(B::Add, K::U),
                Store(K::U),
                Pop,
                tail @ ..,
            ] if n == index && delta != index => (Some(*delta), tail),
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
                Dup,
                Load(K::U),
                Global(base),
                Local(n, K::U),
                Bin(B::Add, K::UL),
                Load(K::U8 | K::I8),
                Kst(0),
                Bin(B::Eq, K::UL),
                Cast(K::I, K::U),
                Bin(B::Add, K::U),
                Store(K::U),
                Pop,
                tail @ ..,
            ] if n == index && sum != index && Some(*sum) != stride => {
                (Action::CountZero(*sum), base, tail)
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
        if next != step || code.is_empty() {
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
}
impl Selection {
    pub const LEN: usize = 18;
    pub fn parse(ops: &[Op]) -> Option<Self> {
        let [
            Jz(other),
            Addr(dst),
            Dup,
            Load(a),
            Local(rhs, b),
            Bin(yes, c),
            Store(d),
            Pop,
            Jump(end),
            Label(alt),
            Addr(out),
            Dup,
            Load(e),
            Local(right, f),
            Bin(no, g),
            Store(h),
            Pop,
            Label(done),
            ..,
        ] = ops
        else {
            return None;
        };
        if other != alt
            || end != done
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
