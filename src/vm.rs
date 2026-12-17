//! A portable interpreter for checking IR on hosts such as Apple Silicon.
//! Addresses are byte offsets into virtual stack memory, never host pointers.
use crate::{
    Result, error,
    ir::{self, Module, Op::*, When},
};
use alloc::{string::ToString, vec, vec::Vec};

struct Vm {
    mem: Vec<i64>,
    out: Vec<u8>,
    steps: usize,
}
pub fn run(module: &Module<'_>) -> Result<(i32, Vec<u8>)> {
    let mut vm = Vm {
        mem: Vec::new(),
        out: Vec::new(),
        steps: 10_000_000,
    };
    let code = vm.call(module, module.main, &[], 0)?;
    Ok((code, vm.out))
}
impl Vm {
    fn call(&mut self, module: &Module<'_>, id: usize, args: &[i64], depth: usize) -> Result<i32> {
        let f = &module.funcs[id];
        let fail = || error(f.name.at, "invalid IR stack or address");
        if depth >= 128 {
            return Err(error(f.name.at, "interpreter recursion limit exceeded"));
        }
        let base = self.mem.len();
        let end = base + f.frame / 4;
        self.mem.resize(end, 0);
        for (i, &arg) in args.iter().enumerate() {
            self.mem[end - 2 * (i + 1)] = arg;
        }
        let mut labels = vec![0; f.labels];
        for (pc, op) in f.ops.iter().enumerate() {
            if let Label(i) = *op {
                labels[i] = pc;
            }
        }
        let mut stack = Vec::<i64>::new();
        let mut pc = 0;
        loop {
            if self.steps == 0 || self.out.len() > 1 << 20 {
                return Err(error(f.name.at, "interpreter resource limit exceeded"));
            }
            self.steps -= 1;
            let op = f.ops.get(pc).ok_or_else(fail)?;
            pc += 1;
            match *op {
                Const(v) => stack.push(i64::from(v)),
                Addr(n) => stack.push((end * 4 - n) as i64),
                Local(n, _) => stack.push(self.mem[end - n / 4]),
                Read(_) => {
                    let p = stack.pop().ok_or_else(fail)? as usize;
                    stack.push(*self.mem.get(p / 4).ok_or_else(fail)?);
                }
                Assign(_) => {
                    let value = stack.pop().ok_or_else(fail)?;
                    let p = stack.pop().ok_or_else(fail)? as usize;
                    *self.mem.get_mut(p / 4).ok_or_else(fail)? = value;
                    stack.push(value);
                }
                Dup => stack.push(*stack.last().ok_or_else(fail)?),
                Drop => {
                    stack.pop().ok_or_else(fail)?;
                }
                Update(ty, delta, when) => {
                    let p = stack.pop().ok_or_else(fail)? as usize;
                    let cell = self.mem.get_mut(p / 4).ok_or_else(fail)?;
                    let old = *cell;
                    *cell = if ty == ir::Ty::Int {
                        i64::from((old as i32).wrapping_add(delta))
                    } else {
                        old + i64::from(delta)
                    };
                    stack.push(if when == When::Before { *cell } else { old });
                }
                Index => {
                    let index = stack.pop().ok_or_else(fail)? as i32;
                    *stack.last_mut().ok_or_else(fail)? += i64::from(index) * 4;
                }
                Unary(s) => {
                    let a = stack.last_mut().ok_or_else(fail)?;
                    *a = i64::from(ir::unary(s, *a as i32));
                }
                Binary(s) => {
                    let b = stack.pop().ok_or_else(fail)? as i32;
                    let a = stack.last_mut().ok_or_else(fail)?;
                    *a = i64::from(
                        ir::binary(s, *a as i32, b)
                            .ok_or_else(|| error(f.name.at, "invalid integer operation"))?,
                    );
                }
                Jump(i) => pc = labels[i],
                Jz(i) => {
                    if stack.pop().ok_or_else(fail)? == 0 {
                        pc = labels[i];
                    }
                }
                Label(_) => {}
                Call(_, ref types, target) => {
                    let split = stack.len().checked_sub(types.len()).ok_or_else(fail)?;
                    let result = self.call(module, target, &stack[split..], depth + 1)?;
                    stack.truncate(split);
                    stack.push(i64::from(result));
                }
                Return => {
                    self.mem.truncate(base);
                    return Ok(stack.pop().ok_or_else(fail)? as i32);
                }
                Text(ref bytes) => self.out.extend_from_slice(bytes),
                Decimal(n) | Character(n) => {
                    let v = *stack.iter().rev().nth(n).ok_or_else(fail)?;
                    if matches!(op, Decimal(_)) {
                        self.out.extend_from_slice(v.to_string().as_bytes());
                    } else {
                        self.out.push(v as u8);
                    }
                }
                Putchar => {
                    let v = stack.last_mut().ok_or_else(fail)?;
                    *v &= 255;
                    self.out.push(*v as u8);
                }
            }
        }
    }
}
