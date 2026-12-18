//! Constant evaluation never reads the program's memory. A complex pair
//! and any spills introduced during arithmetic lowering live only here.
use super::*;

#[derive(Clone, Copy)]
enum Value {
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
impl Compiler {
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
            self.constants[id].insert((off + i * self.types.size(component(ty)), 0), word);
            self.emit(Kst(word));
        }
        self.pair(ty)
    }
    pub(super) fn fold(&mut self, start: usize) -> Result<i64> {
        self.fold_value(start)?
            .number()
            .ok_or_else(|| self.err("expected scalar constant"))
    }
    fn fold_value(&mut self, start: usize) -> Result<Value> {
        use Value::{Number, Second};
        if let [Kst(n)] = self.f.ops[start..] {
            self.f.ops.truncate(start);
            return Ok(Number(n));
        }
        let ops = self.f.ops.split_off(start);
        let mut values = Vec::new();
        let mut spills = BTreeMap::new();
        let mut pc = 0;
        let invalid = || self.err("not a constant expression");
        let pop = |v: &mut Vec<Value>| v.pop().and_then(Value::number).ok_or_else(invalid);
        while let Some(&op) = ops.get(pc) {
            pc += 1;
            match op {
                Kst(v) => values.push(Number(v)),
                Pair(k, _) => {
                    let y = pop(&mut values)?;
                    let x = pop(&mut values)?;
                    values.push(Value::Pair(k.normalize(x), k.normalize(y)));
                }
                Dup => values.push(*values.last().ok_or_else(invalid)?),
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
                Local(slot, K::UL) => values.push(*spills.get(&slot).ok_or_else(invalid)?),
                Addr(_) if let Some(&Direct(id, 5)) = ops.get(pc) => {
                    let split = values.len().checked_sub(4).ok_or_else(invalid)?;
                    let name = &self.module.funcs[id].name;
                    let pair = muldiv(name, &values[split..]).ok_or_else(invalid)?;
                    values.truncate(split);
                    values.push(pair);
                    pc += 1;
                }
                Bin(b, k) => {
                    let y = pop(&mut values)?;
                    let x = pop(&mut values)?;
                    values.push(Number(b.eval(k, x, y).ok_or_else(invalid)?));
                }
                Cast(a, b) => {
                    let v = pop(&mut values)?;
                    values.push(Number(a.cast(v, b)));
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
            [v] => Ok(*v),
            _ => Err(invalid()),
        }
    }
}
