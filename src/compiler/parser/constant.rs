//! Constant evaluation never reads the program's memory. A complex pair
//! and any spills introduced during arithmetic lowering live only here.
use super::*;

#[derive(Clone)]
enum Value {
    Wide(Integer),
    Destination,
    Address,
    Number(i64),
    Pair(i64, i64),
    Second(i64),
}
impl Value {
    fn number(self) -> Option<i64> {
        if let Self::Number(x) = self {
            Some(x)
        } else {
            None
        }
    }
}
fn muldiv(name: &str, words: &[Value]) -> Option<Value> {
    let [
        Value::Number(a),
        Value::Number(b),
        Value::Number(c),
        Value::Number(d),
    ] = *words
    else {
        return None;
    };
    let [a, b, c, d] = [a, b, c, d].map(|v| f64::from_bits(v as u64));
    let (x, y) = match name {
        "__rcc_cprod" => (a * c - b * d, a * d + b * c),
        "__rcc_cquot" if c != 0. || d != 0. => {
            if c.abs() >= d.abs() {
                let s = d / c;
                let q = c + s * d;
                ((a + b * s) / q, (b - a * s) / q)
            } else {
                let s = c / d;
                let q = d + s * c;
                ((a * s + b) / q, (b * s - a) / q)
            }
        }
        _ => return None,
    };
    Some(Value::Pair(x.to_bits() as i64, y.to_bits() as i64))
}
// Only the compiler's pure arithmetic helpers participate in a constant
// expression. Never execute user code or dereference a program pointer.
fn wide_call(name: &str, args: &[Value], mode: i64) -> Option<Value> {
    use Value::{Destination as D, Number as N, Wide as W};
    Some(match (name, args) {
        ("__rcc_wide_cast", [N(a), N(0), N(t), D]) => W(Integer::from_real(*a as u64, *t)?),
        ("__rcc_wide_cast", [N(a), N(from), N(t), D]) if from.unsigned_abs() <= 64 => {
            W(Integer(alloc::vec![*a as u64]).resize(*from, *t))
        }
        ("__rcc_wide_cast", [W(a), N(from), N(t), D]) if from.unsigned_abs() > 64 => {
            W(a.clone().resize(*from, *t))
        }
        ("__rcc_wide_truth", [W(a), N(_)]) => N(i64::from(a.bit_len() != 0)),
        ("__rcc_wide_cmp", [W(a), W(b), N(t)]) => N(a.cmp_signed(b, *t)),
        ("__rcc_wide_float", [W(a), N(t), N(p)]) => N(a.real(*t, *p as usize, mode).0),
        ("__rcc_wide_eval", [W(a), W(b), N(t), N(op), D]) => W(a.calculate(Some(b), 0, *t, *op)?),
        ("__rcc_wide_eval", [W(a), N(n), N(t), N(op), D]) => W(a.calculate(None, *n, *t, *op)?),
        ("__rcc_wide_bits_op", [W(a), N(t), N(op), D | N(0)]) => match a.bits_op(*t, *op)? {
            integer::BitResult::Integer(x) => W(x),
            integer::BitResult::Count(x) => N(x),
        },
        _ => return None,
    })
}

impl Compiler {
    // Hold literals out of the image until constant evaluation is over.
    // For instance, a static assertion may consume a huge integer without
    // the executable needing a single byte of its representation.
    pub(super) fn big_data(&mut self, x: Integer) -> usize {
        let handle = usize::MAX / 2 - self.wide_literals.len();
        self.wide_literals.insert(handle, x);
        handle
    }
    pub(super) fn materialize_wide(&mut self) {
        if self.wide_literals.is_empty() {
            return;
        }
        let mut placed = BTreeMap::<&Integer, usize>::new();
        for f in &mut self.module.funcs {
            for op in &mut f.ops {
                if let Global(key) = op
                    && let Some(x) = self.wide_literals.get(key)
                {
                    *key = *placed.entry(x).or_insert_with(|| {
                        let at = self.module.data.len().next_multiple_of(8);
                        self.module.data.resize(at, 0);
                        self.module
                            .data
                            .extend(x.0.iter().flat_map(|word| word.to_le_bytes()));
                        !at
                    });
                }
            }
        }
    }
    pub(super) fn try_wide(&mut self, name: &str, args: usize, output: bool) -> bool {
        // Floating point results at run time depend on the live rounding
        // direction and must also update the floating point status flags.
        if name == "__rcc_wide_float" {
            return false;
        }
        let Some(start) = self.f.ops.len().checked_sub(args) else {
            return false;
        };
        let mut values = Vec::with_capacity(args + 1);
        for op in &self.f.ops[start..] {
            match op {
                Kst(v) => values.push(Value::Number(*v)),
                Global(key) if let Some(n) = self.wide_literals.get(key) => {
                    values.push(Value::Wide(n.clone()))
                }
                _ => return false,
            }
        }
        if output {
            values.push(Value::Destination);
        }
        let op = match wide_call(name, &values, 0) {
            Some(Value::Wide(x)) => Global(self.big_data(x)),
            Some(Value::Number(n)) => Kst(n),
            _ => return false,
        };
        self.f.ops.truncate(start);
        self.emit(op);
        true
    }
    pub(super) fn fold_wide(&mut self, mark: usize) -> Result<Integer> {
        let Value::Wide(x) = self.fold_value(mark)? else {
            return Err(self.err("expected bit-precise constant"));
        };
        Ok(x)
    }
    pub(super) fn const_integer(
        &mut self,
        start: usize,
        from: T,
        to: T,
        field: Option<Bits>,
    ) -> Result<i64> {
        let src = self.descriptor(from);
        let dest = self.descriptor(to);
        let x = match self.fold_value(start)? {
            Value::Wide(n) => n,
            Value::Number(n) if integral(from) => Integer(alloc::vec![n as u64]),
            _ => return Err(self.err("expected integer constant")),
        };
        if self.types.kind(to).real() {
            let (v, exact) = x.real(
                src,
                if to == FLOAT { 24 } else { 53 },
                self.fp.state.round.unwrap_or_default(),
            );
            if exact {
                return Ok(v);
            }
        } else if (matches!(self.types[to], Type::Ptr(..)) || to == NULLPTR) && x.bit_len() == 0 {
            return Ok(0);
        } else if integral(to) {
            let width = if underlying(to) == BOOL {
                1
            } else if let Some(b) = field {
                i64::from(b.width) * dest.signum()
            } else {
                dest
            };
            if x.fits(src, width) {
                let out = x.resize(src, dest);
                return if wide(to) {
                    Ok(self.big_data(out) as i64)
                } else {
                    Ok(out.low())
                };
            }
        }
        Err(self.err("constexpr initializer is not exactly representable"))
    }
    pub(super) fn const_complex(
        &mut self,
        start: usize,
        src: T,
        ty: T,
        id: usize,
        off: usize,
    ) -> Result<()> {
        if !arithmetic(src) {
            return Err(self.err("expected arithmetic constant"));
        }
        let parts = match self.fold_value(start)? {
            Value::Pair(a, b) => [a, b],
            Value::Number(a) => [a, 0],
            _ => return Err(self.err("invalid complex constant")),
        };
        for (i, n) in parts.into_iter().enumerate() {
            let mark = self.f.ops.len();
            self.emit(Kst(n));
            let word = self.const_scalar(mark, component(src), component(ty), None)?;
            self.constants[id].insert(
                off + i * self.types.size(component(ty)),
                component(ty),
                None,
                word,
            );
            self.emit(Kst(word));
        }
        self.pair(ty)
    }
    pub(super) fn static_value(&mut self, start: usize, actual: T) -> Result<()> {
        // The unnamed function contains static and thread initializers.
        // Automatic initializers run in their enclosing named function.
        if !self.f.name.is_empty() {
            return Ok(());
        }
        let ops = &self.f.ops[start..];
        if matches!(ops, [Kst(_)]) {
            return Ok(());
        }
        match self.evaluate(ops) {
            Ok(Value::Number(n)) if self.fp.state.round.is_some() => {
                self.f.ops.truncate(start);
                self.emit(Kst(n));
                Ok(())
            }
            Ok(Value::Number(_) | Value::Pair(..) | Value::Wide(_)) => Ok(()),
            Ok(Value::Address) if self.types.element(actual).is_some() => Ok(()),
            _ => Err(self.err("static initializer is not a constant expression")),
        }
    }
    pub(super) fn fold(&mut self, start: usize) -> Result<i64> {
        self.fold_value(start)?
            .number()
            .ok_or_else(|| self.err("expected scalar constant"))
    }
    fn fold_value(&mut self, start: usize) -> Result<Value> {
        use Value::Number;
        if let [Kst(n)] = self.f.ops[start..] {
            self.f.ops.truncate(start);
            return Ok(Number(n));
        }
        let result = self.evaluate(&self.f.ops[start..]);
        self.f.ops.truncate(start);
        result
    }
    // A null pointer constant is a property of the entire operand,
    // not just its final instruction. Preserve short-circuit control
    // flow and evaluate no calls, loads or user-visible side effects.
    pub(super) fn constant_zero(&self, start: usize, end: usize) -> bool {
        let Some(ops) = self.f.ops.get(start..end) else {
            return false;
        };
        match ops {
            [Kst(x)] => *x == 0,
            [Global(k)] => self.wide_literals.get(k).is_some_and(|n| n.bit_len() == 0),
            _ => match self.evaluate(ops) {
                Ok(Value::Number(n)) => n == 0,
                Ok(Value::Wide(n)) => n.bit_len() == 0,
                _ => false,
            },
        }
    }
    // Find a pure integer suffix of the stack program. Walking backwards
    // avoids a separate nesting limit for long chains of arithmetic.
    pub(super) fn constant_word(&self, end: usize) -> Option<(usize, i64)> {
        let ops = &self.f.ops[..end];
        if let Some(Kst(n)) = ops.last() {
            return Some((end - 1, *n));
        }
        let mut needed = 1usize;
        for (i, &op) in ops.iter().enumerate().rev() {
            match op {
                Kst(_) => needed -= 1,
                Cast(a, b) if !a.real() && !b.real() => {}
                Bin(_, k) if !k.real() => needed += 1,
                _ => return None,
            }
            if needed == 0 {
                return Some((i, self.evaluate(&ops[i..]).ok()?.number()?));
            }
        }
        None
    }
    fn evaluate(&self, ops: &[Op]) -> Result<Value> {
        use Value::{Address, Number, Second};
        let mut values = Vec::new();
        let mut spills = BTreeMap::new();
        let mut pc = 0;
        let mut fp = self.fp.state.round.unwrap_or_default();
        let invalid = || self.err("not a constant expression");
        let pop = |v: &mut Vec<Value>| v.pop().and_then(Value::number).ok_or_else(invalid);
        while let Some(&op) = ops.get(pc) {
            pc += 1;
            match op {
                Kst(v) => values.push(Number(v)),
                Global(base) if let Some(x) = self.wide_literals.get(&base) => {
                    values.push(Value::Wide(x.clone()))
                }
                Global(base)
                    if matches!(ops.get(pc), Some(Clear(_)))
                        && let Some(&n) = self.literal_initializers.get(&base) =>
                {
                    pc = pc - 1 + n;
                }
                Global(_) | Func(_) => values.push(Address),
                Addr(n) if n > usize::MAX / 2 && self.f.name.is_empty() => values.push(Address),
                Offset(_) if matches!(values.last(), Some(Address)) => {}
                Load(K::UL) if matches!(values.last(), Some(Value::Wide(_))) => {
                    let Some(Value::Wide(x)) = values.pop() else {
                        unreachable!()
                    };
                    values.push(Number(x.low()));
                }
                Addr(_)
                    if let Some(&Direct(id, _, _)) = ops.get(pc)
                        && self.module.funcs[id].name.starts_with("__rcc_wide_") =>
                {
                    values.push(Value::Destination)
                }
                Direct(id, n, _) if self.module.funcs[id].name.starts_with("__rcc_wide_") => {
                    let split = values.len().checked_sub(n as usize).ok_or_else(invalid)?;
                    let v = wide_call(&self.module.funcs[id].name, &values[split..], fp)
                        .ok_or_else(invalid)?;
                    values.truncate(split);
                    values.push(v);
                }
                Pair(k, _) => {
                    let y = pop(&mut values)?;
                    let x = pop(&mut values)?;
                    values.push(Value::Pair(k.normalize(x), k.normalize(y)));
                }
                Dup => values.push(values.last().ok_or_else(invalid)?.clone()),
                Swap if values.len() >= 2 => {
                    let n = values.len();
                    values.swap(n - 1, n - 2);
                }
                Offset(4 | 8) => {
                    let Some(Value::Pair(_, b)) = values.pop() else {
                        return Err(invalid());
                    };
                    values.push(Second(b));
                }
                Load(K::F | K::D) => {
                    let Some(Value::Pair(v, _) | Second(v)) = values.pop() else {
                        return Err(invalid());
                    };
                    values.push(Number(v));
                }
                Addr(slot) if matches!(ops[pc..], [Swap, Store(K::UL), Pop, ..]) => {
                    spills.insert(slot, values.pop().ok_or_else(invalid)?);
                    pc += 3;
                }
                Local(slot, K::UL) => values.push(spills.get(&slot).ok_or_else(invalid)?.clone()),
                Addr(_) if let Some(&Direct(id, 5, _)) = ops.get(pc) => {
                    let split = values.len().checked_sub(4).ok_or_else(invalid)?;
                    let name = &self.module.funcs[id].name;
                    let pair = muldiv(name, &values[split..]).ok_or_else(invalid)?;
                    values.truncate(split);
                    values.push(pair);
                    pc += 1;
                }
                Bin(b, k) => {
                    let y = values.pop().ok_or_else(invalid)?;
                    let x = values.pop().ok_or_else(invalid)?;
                    let result = match (x, y, b) {
                        (Number(x), Number(y), _) => {
                            let result = if k.real() && fp != 0 {
                                crate::compiler::ir::float::binary(b, k, x, y, &mut fp)
                            } else {
                                b.eval_constant(k, x, y)
                            };
                            Number(result.ok_or_else(invalid)?)
                        }
                        (Address, Number(_), B::Add | B::Sub) | (Number(_), Address, B::Add)
                            if !k.real() =>
                        {
                            Address
                        }
                        _ => return Err(invalid()),
                    };
                    values.push(result);
                }
                Cast(a, b) => {
                    let v = pop(&mut values)?;
                    values.push(Number(crate::compiler::ir::float::cast(a, v, b, &mut fp)));
                }
                Jz(label) | Jump(label) => {
                    if matches!(op, Jump(_)) || pop(&mut values)? == 0 {
                        pc += ops[pc..]
                            .iter()
                            .position(|&x| matches!(x,Label(n) if n==label))
                            .ok_or_else(invalid)?
                            + 1;
                    }
                }
                Label(_) => {}
                _ => return Err(invalid()),
            }
        }
        match values.as_slice() {
            [v] => Ok(v.clone()),
            _ => Err(invalid()),
        }
    }
}
