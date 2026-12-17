//! Typed stack operations. Slots and branch labels are local to a function.
//! int is signed i32. Ptr is int * and advances four bytes per element.
use crate::{Result, error, lex::Token};
use alloc::{collections::BTreeMap, format, vec::Vec};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ty {
    Int,
    Ptr,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    Before,
    After,
}
#[derive(Debug)]
pub enum Op<'s> {
    Const(i32),
    Addr(usize),
    Local(usize, Ty),
    Read(Ty),
    Assign(Ty),
    Dup,
    Drop,
    Update(Ty, i32, When),
    Unary(&'s str),
    Binary(&'s str),
    Index,
    Jump(usize),
    Jz(usize),
    Label(usize),
    Call(Token<'s>, Vec<Ty>, usize),
    Return,
    Text(Vec<u8>),
    Decimal(usize),
    Character(usize),
    Putchar,
}
#[derive(Debug)]
pub struct Function<'s> {
    pub name: Token<'s>,
    pub params: Vec<Ty>,
    pub frame: usize,
    pub labels: usize,
    pub ops: Vec<Op<'s>>,
}
#[derive(Default, Debug)]
pub struct Module<'s> {
    pub funcs: Vec<Function<'s>>,
    pub main: usize,
    pub declarations: BTreeMap<&'s str, Vec<Ty>>,
}

impl Module<'_> {
    pub fn resolve(&mut self) -> Result<()> {
        let mut ids = BTreeMap::new();
        for (i, f) in self.funcs.iter().enumerate() {
            if ids.insert(f.name.text, i).is_some() {
                return Err(error(f.name.at, "duplicate function definition"));
            }
            if f.name.text == "main" && !f.params.is_empty() {
                return Err(error(f.name.at, "main must have no parameters"));
            }
        }
        self.main = *ids
            .get("main")
            .ok_or_else(|| error(0, "missing main function"))?;
        for f in &mut self.funcs {
            for op in &mut f.ops {
                if let Op::Call(tok, args, id) = op {
                    *id = *ids.get(tok.text).ok_or_else(|| {
                        error(tok.at, format!("undefined function '{}'", tok.text))
                    })?;
                    if self.declarations.get(tok.text) != Some(args) {
                        return Err(error(
                            tok.at,
                            format!("argument mismatch for '{}'", tok.text),
                        ));
                    }
                }
            }
        }
        Ok(())
    }

    pub fn fold(&mut self) {
        use Op::*;
        for f in &mut self.funcs {
            let mut out = Vec::with_capacity(f.ops.len());
            for op in core::mem::take(&mut f.ops) {
                match (&op, out.as_slice()) {
                    (Unary(s), [.., Const(a)]) => {
                        let x = unary(s, *a);
                        out.pop();
                        out.push(Const(x));
                    }
                    (Binary(s), [.., Const(a), Const(b)]) => {
                        if let Some(x) = binary(s, *a, *b) {
                            out.truncate(out.len() - 2);
                            out.push(Const(x));
                        } else {
                            out.push(op);
                        }
                    }
                    (Read(ty), [.., Addr(n)]) => {
                        let load = Local(*n, *ty);
                        out.pop();
                        out.push(load);
                    }
                    (Drop, [.., Const(_) | Local(_, _) | Addr(_)]) => {
                        out.pop();
                    }
                    _ => out.push(op),
                }
            }
            f.ops = out;
        }
    }
}
pub fn unary(s: &str, a: i32) -> i32 {
    match s {
        "-" => a.wrapping_neg(),
        "!" => i32::from(a == 0),
        "~" => !a,
        _ => a,
    }
}
pub fn binary(s: &str, a: i32, b: i32) -> Option<i32> {
    Some(match s {
        "+" => a.wrapping_add(b),
        "-" => a.wrapping_sub(b),
        "*" => a.wrapping_mul(b),
        "/" => a.checked_div(b)?,
        "%" => a.checked_rem(b)?,
        "&" => a & b,
        "|" => a | b,
        "^" => a ^ b,
        "<<" => a.wrapping_shl(b as u32),
        ">>" => a.wrapping_shr(b as u32),
        "==" => i32::from(a == b),
        "!=" => i32::from(a != b),
        "<" => i32::from(a < b),
        ">" => i32::from(a > b),
        "<=" => i32::from(a <= b),
        ">=" => i32::from(a >= b),
        _ => return None,
    })
}
