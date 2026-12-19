//! Vector prefixes for unit-stride elementwise loops. Enter once at the
//! initial jump to the test. The ordinary loop still handles every tail,
//! short trip count, and dynamically detected memory dependence.
use super::*;
use crate::compiler::ir::Op;
mod plan;
mod x86;
pub(super) use plan::{ACC, CONSTANT, Plan, Term};
pub(super) struct Lanes {
    pub index: usize,
    pub counter: K,
    pub end: Op,
    pub element: K,
    pub arrays: Vec<Op>,
    pub constants: Vec<Op>,
    pub reduce: Option<(usize, B)>,
    terms: Vec<Term>,
    output: u8,
}

fn intern<T: PartialEq>(list: &mut Vec<T>, value: T) -> u8 {
    if let Some(i) = list.iter().position(|x| *x == value) {
        i as u8
    } else {
        list.push(value);
        (list.len() - 1) as u8
    }
}

impl Lanes {
    pub fn parse(f: &Function, pc: usize) -> Option<Self> {
        let [Jump(test), Label(body), ref ops @ ..] = f.ops[pc..] else {
            return None;
        };
        if f.volatile || test == body {
            return None;
        }
        let n = ops.iter().take(64).position(|op| matches!(op, Label(_)))?;
        let (&Update(index, counter, 1), mut expr) = ops[..n].split_last()? else {
            return None;
        };
        let [Label(l), Local(slot, t), end, Bin(B::Ge, k), Jz(back), ..] = ops[n..] else {
            return None;
        };
        if l != test
            || slot != index
            || t != counter
            || t != k
            || back != body
            || t.real()
            || t.size() < 4
        {
            return None;
        }
        match end {
            Kst(v) if t.normalize(v) == v && (v as u64) >= 2 => {}
            Local(s, b) if b == t && s != index => {}
            _ => return None,
        }
        let (element, reduce) = match *expr {
            [ref a @ .., Store(k), Pop] => {
                expr = a;
                (k, None)
            }
            [
                Local(s, k),
                ref a @ ..,
                Bin(op @ (B::Add | B::Xor | B::And | B::Or), ty),
                Save(d, out),
            ] if s == d
                && k == ty
                && ty == out
                && !k.real()
                && k.size() >= 4
                && s != index
                && !matches!(end,Local(v,_) if v==s) =>
            {
                expr = a;
                (k, Some((s, op)))
            }
            _ => return None,
        };
        let mut p = Self {
            index,
            counter,
            end,
            element,
            reduce,
            terms: Vec::new(),
            output: 0,
            arrays: Vec::new(),
            constants: Vec::new(),
        };
        let mut stack = Vec::new();
        if reduce.is_none() {
            let (dst, rest) = p.address(expr)?;
            p.arrays.push(dst);
            expr = rest;
            if let [Dup, Load(k), rest @ ..] = expr {
                if *k != element {
                    return None;
                }
                stack.push(intern(&mut p.terms, Term::Read(0)));
                expr = rest;
            }
        }
        while !expr.is_empty() {
            if let Some((src, [Load(k), rest @ ..])) = p.address(expr) {
                if k.size() != element.size() || k.real() != element.real() {
                    return None;
                }
                let id = intern(&mut p.arrays, src);
                stack.push(intern(&mut p.terms, Term::Read(id)));
                expr = rest;
                continue;
            }
            let op = expr[0];
            expr = &expr[1..];
            match op {
                Kst(_) | Local(..) => {
                    if let Local(s, ..) = op
                        && !p.invariant(s)
                    {
                        return None;
                    }
                    stack.push(p.broadcast(op));
                }
                // Only low bits reach integer stores. Promotions and
                // integer casts preserving those bits can be elided.
                Cast(a, b) if p.compatible(a) && p.compatible(b) && !a.real() => {}
                Immediate(b @ (B::Shl | B::Shr), k, d)
                    if !stack.is_empty()
                        && !element.real()
                        && !k.real()
                        && k.size() == element.size()
                        && (1..(k.size() * 8) as i32).contains(&d) =>
                {
                    let x = stack.pop()?;
                    stack.push(intern(&mut p.terms, Term::Shift(b, k, d as u8, x)));
                }
                Bin(b, k) | Immediate(b, k, _) if p.compatible(k) && p.arithmetic(b) => {
                    if let Immediate(_, _, v) = op {
                        stack.push(p.broadcast(Kst(i64::from(v))));
                    }
                    let y = stack.pop()?;
                    let x = stack.pop()?;
                    stack.push(intern(&mut p.terms, Term::Binary(b, x, y)));
                }
                _ => return None,
            }
        }
        if stack.len() != 1
            || p.arrays.len() > 3
            || p.arrays.is_empty()
            || p.constants.len() > 8
            || !p.terms.iter().any(|t| matches!(t, Term::Read(_)))
        {
            return None;
        }
        // A store through an arbitrary pointer must not change a cached
        // scalar, pointer, limit, accumulator or induction variable.
        if f.ops.iter().any(|op| match *op {
            Addr(s) | Pair(_, s) | StackAlloc(s) | StackFree(s) | ZeroVla(s) => {
                !p.invariant(s)
                    || matches!(end,Local(l,_) if l==s)
                    || p.arrays
                        .iter()
                        .chain(&p.constants)
                        .any(|op| matches!(*op,Local(l,_) if l==s))
            }
            _ => false,
        }) {
            return None;
        }
        p.output = stack[0];
        if let Some((_, b)) = reduce {
            let acc = intern(&mut p.terms, Term::Acc);
            p.output = intern(&mut p.terms, Term::Binary(b, acc, p.output));
        }
        Some(p)
    }
    fn invariant(&self, slot: usize) -> bool {
        slot != self.index && self.reduce.is_none_or(|(s, _)| s != slot)
    }
    fn compatible(&self, k: K) -> bool {
        if self.element.real() {
            k == self.element
        } else {
            !k.real() && k.size() >= self.element.size()
        }
    }
    fn arithmetic(&self, b: B) -> bool {
        if self.element.real() {
            matches!(b, B::Add | B::Sub | B::Mul | B::Div)
        } else {
            matches!(b, B::Add | B::Sub | B::And | B::Xor | B::Or)
                || b == B::Mul && self.element.size() <= 4
        }
    }
    fn broadcast(&mut self, op: Op) -> u8 {
        let id = intern(&mut self.constants, op);
        intern(&mut self.terms, Term::Splat(id))
    }
    fn address<'a>(&self, ops: &'a [Op]) -> Option<(Op, &'a [Op])> {
        let [base, Local(i, k), rest @ ..] = ops else {
            return None;
        };
        if *i != self.index
            || *k != self.counter
            || !matches!(*base, Addr(_) | Global(_))
                && !matches!(*base, Local(s,K::UL) if self.invariant(s))
        {
            return None;
        }
        let tail = match rest {
            [Bin(B::Add, K::UL), tail @ ..] if self.element.size() == 1 => tail,
            [
                Immediate(B::Mul, K::L | K::UL, n),
                Bin(B::Add, K::UL),
                tail @ ..,
            ] if *n == self.element.size() as i32 => tail,
            _ => return None,
        };
        Some((*base, tail))
    }
    pub fn scale(&self) -> u32 {
        self.element.size().trailing_zeros()
    }
    pub fn lanes(&self) -> u8 {
        16 >> self.scale()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vectorize_only_independent_stores_and_associative_reductions() {
        let mut p = crate::analyze(
            r#"
            typedef unsigned U;
            void apply(U*a,U*b,U*c,U n,U k){
                for(U i=0;i<n;++i) a[i]=(b[i]>>7)^(b[i]+k*c[i]);
            }
            U dot(U *a,U*b,U n,U s){
                for(U i=0;i<n;++i)s+=a[i]*b[i];
                return s;
            }
            double sum(double *a,int n,double s){
                for(int i=0;i<n;++i)s+=a[i];
                return s;
            }
            void changed(U *a,U *b,U n){
                for(U i=0;i<n;i++)a[i]=b[i]+i;
            }
            void observed(U *a,volatile U*b,U n){
                for(U i=0;i<n;i++)a[i]=b[i]+9;
            }
            void escaped(U*b,U n){
                U *a=&n;
                for(U i=0;i<n;i++)a[i]=b[i];
            }
            int main(void){return 0;}
        "#,
        )
        .unwrap();
        p.optimize_size_and_calls();
        let prefix = |name: &str| {
            let f = p.0.funcs.iter().find(|f| f.name == name).unwrap();
            (0..f.ops.len()).find_map(|pc| Lanes::parse(f, pc))
        };
        let apply = prefix("apply").unwrap();
        let plan = apply.plan(true).unwrap();
        assert_eq!(
            plan.code
                .iter()
                .filter(|(_, op)| matches!(op, Term::Read(_)))
                .count(),
            2
        );
        assert!(
            plan.code
                .iter()
                .any(|(_, op)| matches!(op, Term::MultiplyAdd(..)))
        );
        assert!(matches!(prefix("dot").unwrap().reduce, Some((_, B::Add))));
        for name in ["sum", "changed", "observed", "escaped"] {
            assert!(prefix(name).is_none(), "{name}");
        }
    }
}
