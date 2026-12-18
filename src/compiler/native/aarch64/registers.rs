//! Small integer loops with no calls or address escapes. Each local has
//! one register until the exit, and every store targets a local or an
//! explicitly identified global array. X15 holds the bound, X16/X17 are
//! scratch. No platform or callee-saved registers are used.
use super::super::patterns::{Counted, Selection};
use super::*;

#[derive(Clone, Copy, PartialEq)]
enum Input {
    Slot(usize),
    Array(usize),
    Literal(i32),
}
#[derive(Default)]
struct Registers {
    values: Vec<(Input, bool)>,
}
impl Registers {
    fn reg(&self, key: Input) -> Option<u32> {
        self.values
            .iter()
            .position(|x| x.0 == key)
            .map(|i| i as u32)
    }
    fn reserve(&mut self, key: Input, written: bool) {
        if let Some(i) = self.reg(key) {
            self.values[i as usize].1 |= written;
        } else {
            self.values.push((key, written));
        }
    }
    fn temporary(&self, depth: usize) -> Option<u32> {
        let r = self.values.len() + depth;
        (r < 15).then_some(r as u32)
    }
    fn allocate(c: &Counted<'_>) -> Option<Self> {
        use Input::*;
        let mut r = Registers::default();
        r.reserve(Slot(c.index), true);
        for &op in c.code {
            match op {
                Local(n, K::U | K::I) => r.reserve(Slot(n), false),
                Addr(n) if n != c.index => r.reserve(Slot(n), true),
                Global(n) => r.reserve(Array(n), false),
                Kst(n) if (i32::MIN as i64..=u32::MAX as i64).contains(&n) => {
                    r.reserve(Literal(n as i32), false)
                }
                Immediate(B::Add | B::Sub | B::Mul | B::And | B::Or | B::Xor, K::U | K::I, n) => {
                    r.reserve(Literal(n), false)
                }
                Local(..) | Addr(..) | Kst(..) | Update(..) | Call(..) | Direct(..) | Trap(..)
                | Ret | RetCopy(..) => return None,
                _ => {}
            }
            if r.values.len() > 14 {
                return None;
            }
        }
        Some(r)
    }
}

#[derive(Clone, Copy)]
enum Value {
    Place(u32),
    Pointer(u32),
    Word(u32, K),
    Scaled(u32, K, i32),
}
impl Value {
    fn word(self) -> Option<u32> {
        if let Self::Word(r, _) = self {
            Some(r)
        } else {
            None
        }
    }
}

fn alu(op: B) -> Option<u32> {
    Some(match op {
        B::Add => 0x0b000000,
        B::Sub => 0x4b000000,
        B::Xor => 0x4a000000,
        B::Or => 0x2a000000,
        B::And => 0x0a000000,
        B::Mul => 0x1b007c00,
        _ => return None,
    })
}

impl Arm<'_> {
    pub(super) fn scalar_loop(&mut self, c: &Counted<'_>) -> Option<()> {
        let regs = Registers::allocate(c)?;
        let (mark, globals) = (self.pos(), self.e.globals.len());
        if self.loop_body(c, &regs).is_none() {
            self.e.bytes.truncate(mark);
            self.e.globals.truncate(globals);
            return None;
        }
        Some(())
    }

    fn loop_body(&mut self, c: &Counted<'_>, r: &Registers) -> Option<()> {
        use Input::*;
        use Value::*;
        let code = c.code;
        for (i, &(value, _)) in r.values.iter().enumerate() {
            let reg = i as u32;
            match value {
                Slot(slot) => self.mem(true, K::U, reg, 29, -(slot as i64)),
                Array(off) => self.address(reg, off, false),
                Literal(n) => self.imm(reg, n as i64),
            }
        }
        self.imm(15, c.bound as i64);
        let lt = if c.kind == K::U { 3 } else { 11 };
        self.emit(0x6b0f001f); // cmp w0,w15
        let skip = self.hole(0x54000000 | (lt ^ 1));
        let start = self.pos();
        let mut stack = Vec::<Value>::new();
        let mut i = 0;
        while i < code.len() {
            let op = code[i];
            i += 1;
            let depth = stack.len();
            let dest = |stack: &[Value], after: usize| {
                if let [Place(d)] = stack
                    && matches!(&code[after..], [Store(K::I | K::U), Pop, ..])
                {
                    Some(*d)
                } else {
                    r.temporary(stack.len())
                }
            };
            match op {
                Addr(n) if depth == 0 => stack.push(Place(r.reg(Slot(n))?)),
                Local(n, k @ (K::I | K::U)) => stack.push(Word(r.reg(Slot(n))?, k)),
                Kst(n) => stack.push(Word(
                    r.reg(Literal(n as i32))?,
                    if n < 0 { K::I } else { K::U },
                )),
                Global(g) => stack.push(Pointer(r.reg(Array(g))?)),
                Dup if depth == 1 => stack.push(stack[0]),
                Load(k @ (K::I | K::U)) => {
                    let reg = match stack.pop()? {
                        Place(d) => d,
                        Pointer(p) => {
                            let d = dest(&stack, i)?;
                            self.mem(true, K::U, d, p, 0);
                            d
                        }
                        _ => return None,
                    };
                    stack.push(Word(reg, k));
                }
                Store(K::I | K::U) if depth == 2 && matches!(code.get(i), Some(Pop)) => {
                    let src = stack.pop()?.word()?;
                    match stack.pop()? {
                        Place(d) => self.mov(d, src),
                        Pointer(p) => self.mem(false, K::U, src, p, 0),
                        _ => return None,
                    }
                    i += 1;
                }
                Cast(K::I | K::U, k @ (K::I | K::U)) => {
                    let v = stack.pop()?.word()?;
                    stack.push(Word(v, k));
                }
                Immediate(B::Mul, K::L, scale) => {
                    let Word(v, k) = stack.pop()? else {
                        return None;
                    };
                    stack.push(Scaled(v, k, scale));
                }
                Bin(B::Add, K::UL) => {
                    let Scaled(idx, k, scale) = stack.pop()? else {
                        return None;
                    };
                    let Pointer(base) = stack.pop()? else {
                        return None;
                    };
                    if scale == 4
                        && let Some(&Load(load @ (K::U | K::I))) = code.get(i)
                    {
                        i += 1;
                        let d = dest(&stack, i)?;
                        let extend = if k == K::I { 0x8000 } else { 0 };
                        self.emit(0xb8605800 | extend | idx << 16 | base << 5 | d);
                        stack.push(Word(d, load));
                    } else {
                        let d = r.temporary(stack.len())?;
                        if matches!(scale, 1 | 2 | 4 | 8 | 16) {
                            let extend = if k == K::I { 0x8000 } else { 0 };
                            self.emit(
                                0x8b204000
                                    | extend
                                    | idx << 16
                                    | scale.trailing_zeros() << 10
                                    | base << 5
                                    | d,
                            );
                        } else {
                            if scale < 0 {
                                return None;
                            }
                            self.imm(16, scale as i64);
                            let signed = if k == K::I { 0 } else { 0x800000 };
                            self.emit(0x9b300000 | signed | base << 10 | idx << 5 | d);
                        }
                        stack.push(Pointer(d));
                    }
                }
                Immediate(shift @ (B::Shl | B::Shr), k @ (K::U | K::I), n @ 0..32) => {
                    let src = stack.pop()?.word()?;
                    let n = n as u32;
                    if let Some(&Bin(b, t @ (K::U | K::I))) = code.get(i)
                        && b != B::Mul
                        && let Some(base) = alu(b)
                    {
                        let lhs = stack.pop()?.word()?;
                        i += 1;
                        let d = dest(&stack, i)?;
                        let mode = if shift == B::Shl {
                            0
                        } else if k == K::U {
                            1
                        } else {
                            2
                        };
                        self.emit(base | mode << 22 | src << 16 | n << 10 | lhs << 5 | d);
                        stack.push(Word(d, t));
                    } else {
                        let d = dest(&stack, i)?;
                        let bits = if shift == B::Shl {
                            0x53000000 | ((32 - n) & 31) << 16 | (31 - n) << 10
                        } else {
                            (if k == K::I { 0x13007c00 } else { 0x53007c00 }) | n << 16
                        };
                        self.emit(bits | src << 5 | d);
                        stack.push(Word(d, k));
                    }
                }
                Immediate(b, k @ (K::I | K::U), n) => {
                    let lhs = stack.pop()?.word()?;
                    let d = dest(&stack, i)?;
                    self.emit(alu(b)? | r.reg(Literal(n))? << 16 | lhs << 5 | d);
                    stack.push(Word(d, k));
                }
                Bin(b, k @ (K::U | K::I)) => {
                    let rhs = stack.pop()?.word()?;
                    let lhs = stack.pop()?.word()?;
                    if b.comparison() && stack.is_empty() {
                        let sel = Selection::parse(&code[i..])?;
                        let d = r.reg(Slot(sel.dst))?;
                        let v = r.reg(Slot(sel.rhs))?;
                        let cc = condition(b, k);
                        self.emit(0x6b00001f | rhs << 16 | lhs << 5);
                        self.emit(alu(sel.yes)? | v << 16 | d << 5 | 16);
                        self.emit(alu(sel.no)? | v << 16 | d << 5 | 17);
                        self.emit(0x1a910200 | cc << 12 | d); // csel wD,w16,w17,cc
                        i += Selection::LEN;
                    } else {
                        let d = dest(&stack, i)?;
                        self.emit(alu(b)? | rhs << 16 | lhs << 5 | d);
                        stack.push(Word(d, k));
                    }
                }
                _ => return None,
            }
        }
        if !stack.is_empty() {
            return None;
        }
        self.code(&[0x11000400, 0x6b0f001f]);
        self.back(0x54000000 | lt, start);
        for (i, &(v, written)) in r.values.iter().enumerate() {
            if written && let Slot(n) = v {
                self.mem(false, K::U, i as u32, 29, -(n as i64));
            }
        }
        self.here(skip);
        Some(())
    }
}
