//! x86-64 encoder and rel32 fixups. The closed calling convention passes
//! arguments on the stack in source order and returns a signed int in EAX.
use crate::{
    Result, Target, error,
    ir::{
        Function, Module,
        Op::{self, *},
        Ty::{self, *},
        When,
    },
};
use alloc::{vec, vec::Vec};

struct Code {
    target: Target,
    bytes: Vec<u8>,
    calls: Vec<(usize, usize)>,
    number: usize,
    character: usize,
}
pub fn emit(module: &Module<'_>, target: Target) -> Result<Vec<u8>> {
    let mut c = Code {
        target,
        bytes: Vec::new(),
        calls: Vec::new(),
        number: 0,
        character: 0,
    };
    c.call(module.main);
    c.raw(&[0x89, 0xc7, 0xb8]); // edi = result
    c.int(if target == Target::Linux { 60 } else { 1 });
    c.trap();
    c.raw(&[0x0f, 0x0b]);
    c.helpers();
    let mut starts = Vec::new();
    for f in &module.funcs {
        starts.push(c.bytes.len());
        c.function(f)?;
    }
    for (at, id) in core::mem::take(&mut c.calls) {
        c.patch(at, starts[id]);
    }
    Ok(c.bytes)
}
impl Code {
    fn raw(&mut self, b: &[u8]) {
        self.bytes.extend_from_slice(b);
    }
    fn int(&mut self, x: i32) {
        self.raw(&x.to_le_bytes());
    }
    fn hole(&mut self) -> usize {
        let pos = self.bytes.len();
        self.int(0);
        pos
    }
    fn patch(&mut self, at: usize, to: usize) {
        let rel = to as i32 - at as i32 - 4;
        self.bytes[at..at + 4].copy_from_slice(&rel.to_le_bytes());
    }
    fn call(&mut self, id: usize) {
        self.raw(&[0xe8]);
        let pos = self.hole();
        self.calls.push((pos, id));
    }
    fn helper(&mut self, addr: usize) {
        self.raw(&[0xe8]);
        let pos = self.hole();
        self.patch(pos, addr);
    }
    fn trap(&mut self) {
        self.raw(match self.target {
            Target::Linux => &[0x0f, 0x05],
            Target::RustLinux => &[0xcd, 0x80],
        });
    }
    // Write EDX bytes from RSI. Both ABIs use RDI, RSI, RDX. Handle short writes.
    fn write(&mut self) {
        self.raw(&[0xbf]);
        self.int(1);
        let retry = self.bytes.len();
        self.raw(&[0xb8]);
        self.int(if self.target == Target::Linux { 1 } else { 4 });
        self.trap();
        self.raw(&[
            0x48, 0x85, 0xc0, 0x7e, 0x0b, // test rax,rax; jle done
            0x48, 0x01, 0xc6, 0x29, 0xc2, 0x0f, 0x85,
        ]); // advance, subtract, jne
        let at = self.hole();
        self.patch(at, retry);
    }
    fn helpers(&mut self) {
        self.character = self.bytes.len();
        self.raw(&[0x57, 0x48, 0x89, 0xe6, 0xba]); // push rdi; rsi = rsp
        self.int(1);
        self.write();
        self.raw(&[0x58, 0x0f, 0xb6, 0xc0, 0xc3]);
        self.number = self.bytes.len();
        // Widen before negation so INT_MIN can be printed. R8 retains the sign.
        self.raw(&[
            0x48, 0x83, 0xec, 32, 0x48, 0x63, 0xc7, 0x49, 0x89, 0xc0, 0x48, 0x85, 0xc0, 0x79, 3,
            0x48, 0xf7, 0xd8, 0x48, 0x8d, 0x74, 0x24, 24, 0xb9,
        ]);
        self.int(10);
        let digit = self.bytes.len();
        self.raw(&[
            0x31, 0xd2, 0x48, 0xf7, 0xf1, 0x80, 0xc2, b'0', 0x48, 0xff, 0xce, 0x88, 0x16, 0x48,
            0x85, 0xc0, 0x0f, 0x85,
        ]);
        let at = self.hole();
        self.patch(at, digit);
        self.raw(&[
            0x4d, 0x85, 0xc0, 0x79, 6, 0x48, 0xff, 0xce, 0xc6, 0x06, b'-', 0x48, 0x8d, 0x54, 0x24,
            24, 0x48, 0x29, 0xf2,
        ]);
        self.write();
        self.raw(&[0x48, 0x83, 0xc4, 32, 0xc3]);
    }
    fn text(&mut self, bytes: &[u8]) {
        for chunk in bytes.chunks(4096) {
            self.raw(&[0xe9]);
            self.int(chunk.len() as i32);
            let data = self.bytes.len();
            self.raw(chunk);
            self.raw(&[0x48, 0x8d, 0x35]); // lea rsi, [rip+disp32]
            let at = self.hole();
            self.patch(at, data);
            self.raw(&[0xba]);
            self.int(chunk.len() as i32);
            self.write();
        }
    }
    fn width(&mut self, t: Ty) {
        if t == Ptr {
            self.raw(&[0x48]);
        }
    }
    fn function(&mut self, f: &Function<'_>) -> Result<()> {
        self.raw(&[0x55, 0x48, 0x89, 0xe5, 0x48, 0x81, 0xec]);
        self.int(f.frame as i32);
        for i in 0..f.params.len() {
            self.raw(&[0x48, 0x8b, 0x85]);
            self.int((16 + 8 * (f.params.len() - 1 - i)) as i32);
            self.raw(&[0x48, 0x89, 0x85]);
            self.int(-8 * (i as i32 + 1));
        }
        let mut dest = vec![0; f.labels];
        let mut branches = Vec::new();
        for op in &f.ops {
            match *op {
                Const(v) => {
                    self.raw(&[0x68]);
                    self.int(v);
                }
                Addr(n) => {
                    self.raw(&[0x48, 0x8d, 0x85]);
                    self.int(-(n as i32));
                    self.raw(&[0x50]);
                }
                Local(n, t) => {
                    self.width(t);
                    self.raw(&[0x8b, 0x85]);
                    self.int(-(n as i32));
                    self.raw(&[0x50]);
                }
                Read(t) => {
                    self.raw(&[0x58]);
                    self.width(t);
                    self.raw(&[0x8b, 0x00, 0x50]);
                }
                Assign(t) => {
                    self.raw(&[0x58, 0x59]);
                    self.width(t);
                    self.raw(&[0x89, 0x01, 0x50]);
                }
                Dup => self.raw(&[0xff, 0x34, 0x24]),
                Drop => self.raw(&[0x58]),
                Update(t, delta, when) => {
                    self.raw(&[0x59]);
                    self.width(t);
                    self.raw(&[0x8b, 0x01]); // ecx points to variable
                    if when == When::After {
                        self.raw(&[0x50]);
                    }
                    self.width(t);
                    self.raw(&[0x83, 0xc0, delta as u8]);
                    self.width(t);
                    self.raw(&[0x89, 0x01]);
                    if when == When::Before {
                        self.raw(&[0x50]);
                    }
                }
                Index => self.raw(&[0x59, 0x58, 0x48, 0x63, 0xc9, 0x48, 0x8d, 0x04, 0x88, 0x50]),
                Unary(s) => {
                    self.raw(&[0x58]);
                    match s {
                        "-" => self.raw(&[0xf7, 0xd8]),
                        "~" => self.raw(&[0xf7, 0xd0]),
                        "!" => {
                            self.raw(&[0x85, 0xc0]);
                            self.set(0x94);
                        }
                        "+" => {}
                        _ => return Err(error(f.name.at, "unknown unary operator")),
                    }
                    self.raw(&[0x50]);
                }
                Binary(s) => self.binary(s)?,
                Jump(label) | Jz(label) => {
                    if matches!(op, Op::Jz(_)) {
                        self.raw(&[0x58, 0x85, 0xc0, 0x0f, 0x84]);
                    } else {
                        self.raw(&[0xe9]);
                    }
                    branches.push((self.hole(), label));
                }
                Label(label) => dest[label] = self.bytes.len(),
                Call(_, ref args, id) => {
                    self.call(id);
                    if !args.is_empty() {
                        self.raw(&[0x48, 0x81, 0xc4]);
                        self.int(8 * args.len() as i32);
                    }
                    self.raw(&[0x50]);
                }
                Return => self.raw(&[0x58, 0xc9, 0xc3]),
                Text(ref data) => self.text(data),
                Decimal(n) | Character(n) => {
                    self.raw(&[0x8b, 0xbc, 0x24]);
                    self.int(8 * n as i32);
                    self.helper(if matches!(op, Decimal(_)) {
                        self.number
                    } else {
                        self.character
                    });
                }
                Putchar => {
                    self.raw(&[0x5f]);
                    self.helper(self.character);
                    self.raw(&[0x50]);
                }
            }
        }
        for (at, label) in branches {
            self.patch(at, dest[label]);
        }
        Ok(())
    }

    fn set(&mut self, cc: u8) {
        self.raw(&[0x0f, cc, 0xc0, 0x0f, 0xb6, 0xc0]);
    }
    fn binary(&mut self, s: &str) -> Result<()> {
        self.raw(&[0x59, 0x58]);
        match s {
            "+" => self.raw(&[0x01, 0xc8]),
            "-" => self.raw(&[0x29, 0xc8]),
            "*" => self.raw(&[0x0f, 0xaf, 0xc1]),
            "/" | "%" => {
                self.raw(&[0x99, 0xf7, 0xf9]);
                if s == "%" {
                    self.raw(&[0x89, 0xd0]);
                }
            }
            "<<" => self.raw(&[0xd3, 0xe0]),
            ">>" => self.raw(&[0xd3, 0xf8]),
            "&" => self.raw(&[0x21, 0xc8]),
            "|" => self.raw(&[0x09, 0xc8]),
            "^" => self.raw(&[0x31, 0xc8]),
            _ => {
                self.raw(&[0x39, 0xc8]);
                self.set(match s {
                    "==" => 0x94,
                    "!=" => 0x95,
                    "<" => 0x9c,
                    "<=" => 0x9e,
                    ">" => 0x9f,
                    ">=" => 0x9d,
                    _ => return Err(error(0, "unknown binary operator")),
                });
            }
        }
        self.raw(&[0x50]);
        Ok(())
    }
}
