//! Typed operations use an 8-byte evaluation stack. Float values are
//! promoted to binary64 between memory accesses. Aggregates use addresses.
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
            U => x as u32 as i64,
            F => ((f64::from_bits(x as u64) as f32) as f64).to_bits() as i64,
            _ => x,
        }
    }
    pub fn cast(self, x: i64, to: K) -> i64 {
        if to.real() && !self.real() {
            to.normalize(
                (if self.unsigned() {
                    (x as u64) as f64
                } else {
                    x as f64
                })
                .to_bits() as i64,
            )
        } else if self.real() && !to.real() {
            let d = f64::from_bits(x as u64);
            to.normalize(if to.unsigned() {
                d as u64 as i64
            } else {
                d as i64
            })
        } else {
            to.normalize(x)
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum B {
    Add,
    Sub,
    Mul,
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
    pub fn eval(self, k: K, x: i64, y: i64) -> Option<i64> {
        use B::*;
        if k.real() {
            let (a, b) = (f64::from_bits(x as u64), f64::from_bits(y as u64));
            return Some(
                k.normalize(
                    match self {
                        Add => a + b,
                        Sub => a - b,
                        Mul => a * b,
                        Div => a / b,
                        _ => {
                            return Some(i64::from(match self {
                                Eq => a == b,
                                Ne => a != b,
                                Lt => a < b,
                                Le => a <= b,
                                Gt => a > b,
                                Ge => a >= b,
                                _ => return None,
                            }));
                        }
                    }
                    .to_bits() as i64,
                ),
            );
        }
        let (a, b) = (x as u64, y as u64);
        let unsigned = k.unsigned();
        let less = if unsigned { a < b } else { x < y };
        Some(k.normalize(match self {
            Add => x.wrapping_add(y),
            Sub => x.wrapping_sub(y),
            Mul => x.wrapping_mul(y),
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
    Read,
    Write,
    Open,
    Close,
    Seek,
    Delete,
    Rename,
    Clock,
    Env,
    Time,
    Exit,
    Heap,
    Shell,
    Save,
    Restore,
    Argv,
    Argc,
}
#[derive(Debug, Clone, Copy)]
pub enum Op {
    Kst(i64),
    Addr(usize),
    Global(usize),
    Func(usize),
    Load(K),
    Store(K),
    Copy(usize),
    Clear(usize),
    StackAlloc(usize),
    Dup,
    Pop,
    Swap,
    Rot,
    Cast(K, K),
    Bin(B, K),
    Offset(i64),
    Local(usize, K),
    Jump(usize),
    Jz(usize),
    Label(usize),
    Call(usize),
    Direct(usize, usize),
    Ret,
    RetCopy(usize),
    Va,
    Trap(Sys),
}
#[derive(Default, Debug)]
pub struct Function {
    pub name: String,
    pub params: usize,
    pub frame: usize,
    pub labels: usize,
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
                (Cast(a, b), [.., Kst(x)]) => {
                    let v = a.cast(*x, b);
                    out.pop();
                    out.push(Kst(v));
                }
                (Bin(b, k), [.., Kst(x), Kst(y)]) if let Some(v) = b.eval(k, *x, *y) => {
                    out.truncate(out.len() - 2);
                    out.push(Kst(v));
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
        self.ops = out;
    }
}
#[derive(Debug)]
pub struct Module {
    pub funcs: Vec<Function>,
    pub data: Vec<u8>,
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
            main: 0,
            finish: None,
            warnings: Vec::new(),
        }
    }
}
impl Module {
    pub fn data(&mut self, bytes: &[u8]) -> usize {
        let base = self.data.len().next_multiple_of(8);
        self.data.resize(base, 0);
        self.data.extend_from_slice(bytes);
        base
    }
}
