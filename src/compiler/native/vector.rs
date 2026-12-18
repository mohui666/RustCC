//! Vectorize non-aliasing contiguous integer array updates with runtime SIMD dispatch.
//! Only the innermost subscript varies; compute each row address once.
//! The x86-64 baseline has PMULUDQ for even lanes. A second multiply of
//! the shuffled odd lanes and an unpack recover all four low products.
use super::*;
use crate::compiler::ir::Op;

struct Address<'a> {
    base: usize,
    terms: &'a [Op],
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
    fn emit(&self, e: &mut Encoder) {
        e.global(self.base);
        for term in self.terms.as_chunks::<3>().0 {
            let [Local(slot, _), Immediate(_, _, scale), _] = term else {
                unreachable!()
            };
            e.raw(&[0x8b]);
            let at = e.bytes.len();
            e.frame_offset(*slot);
            e.bytes[at] |= 8;
            e.raw(&[0x48, 0x69, 0xc9]);
            e.int(*scale);
            e.raw(&[0x48, 0x01, 0xc8]);
        }
    }
}
enum Scalar<'a> {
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
impl Encoder {
    // R15D is reserved for CPU capabilities in the private ABI. RustLinux
    // uses only baseline SSE2. Linux AVX requires both hardware support and
    // OS preservation of the XMM and YMM state, tested via XGETBV.
    pub(super) fn cpu_features(&mut self) {
        self.raw(&[0x45, 0x31, 0xff]);
        if self.target == Target::RustLinux {
            return;
        }
        self.raw(&[
            0xb8, 1, 0, 0, 0, 0x0f, 0xa2, 0xf7, 0xc1, 0, 0, 8, 0, 0x0f, 0x84,
        ]);
        let basic = self.hole();
        self.raw(&[
            0x41, 0xff, 0xc7, 0x81, 0xe1, 0, 0, 0, 0x18, 0x81, 0xf9, 0, 0, 0, 0x18, 0x0f, 0x85,
        ]);
        let sse = self.hole();
        self.raw(&[
            0x31, 0xc9, 0x0f, 0x01, 0xd0, 0x83, 0xe0, 6, 0x83, 0xf8, 6, 0x0f, 0x85,
        ]);
        let state = self.hole();
        self.raw(&[
            0xb8, 7, 0, 0, 0, 0x31, 0xc9, 0x0f, 0xa2, 0xf6, 0xc3, 32, 0x74, 3, 0x41, 0xff, 0xc7,
        ]);
        for p in [basic, sse, state] {
            self.here(p);
        }
    }
    fn avx_update(&mut self, op: u8) {
        self.raw(&[0x41, 0x83, 0xff, 2, 0x0f, 0x82]);
        let sse = self.hole();
        self.raw(&[0x83, 0xf9, 8, 0x0f, 0x82]);
        let small = self.hole();
        self.raw(&[0xc5, 0xf9, 0x6e, 0xd2, 0xc4, 0xe2, 0x7d, 0x58, 0xd2]);
        let start = self.bytes.len();
        // vpmulld ymm0,ymm2,[rsi]; combine with [rdi] and store eight lanes.
        self.raw(&[
            0xc4, 0xe2, 0x6d, 0x40, 0x06, 0xc5, 0xfe, 0x6f, 0x0f, 0xc5, 0xf5, op, 0xc0, 0xc5, 0xfe,
            0x7f, 0x07, 0x48, 0x83, 0xc6, 32, 0x48, 0x83, 0xc7, 32, 0x83, 0xe9, 8, 0x83, 0xf9, 8,
            0x0f, 0x83,
        ]);
        let back = self.hole();
        self.patch(back, start);
        self.raw(&[0xc5, 0xf8, 0x77]);
        self.here(small);
        self.here(sse);
    }
    fn sse_combine(&mut self, op: u8, start: usize) {
        self.raw(&[
            0xf3, 0x0f, 0x6f, 0x0f, 0x66, 0x0f, op, 0xc8, 0xf3, 0x0f, 0x7f, 0x0f, 0x48, 0x83, 0xc6,
            16, 0x48, 0x83, 0xc7, 16, 0x83, 0xe9, 4, 0x83, 0xf9, 4, 0x0f, 0x83,
        ]);
        let again = self.hole();
        self.patch(again, start);
    }
    pub(super) fn vector_update(&mut self, mut code: &[Op], idx: usize, bound: i32) -> Option<()> {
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
        let (scalar_op, vector_op) = match op {
            B::Add => (0x01, 0xfe),
            B::Sub => (0x29, 0xfa),
            B::Xor => (0x31, 0xef),
            B::And => (0x21, 0xdb),
            B::Or => (0x09, 0xeb),
            _ => return None,
        };
        // Never move a possibly trapping load before the zero-trip check.
        self.load(K::U, Some(idx));
        self.raw(&[0x3d]);
        self.int(bound);
        self.raw(&[0x0f, 0x83]);
        let done = self.hole();
        self.raw(&[0x41, 0x89, 0xc0]);
        out.emit(self);
        self.raw(&[0x4a, 0x8d, 0x3c, 0x80]);
        src.emit(self);
        self.raw(&[0x4a, 0x8d, 0x34, 0x80]);
        match factor {
            Scalar::Literal(n) => {
                self.raw(&[0xba]);
                self.int(n);
            }
            Scalar::Local(n) => {
                self.load(K::U, Some(n));
                self.raw(&[0x89, 0xc2]);
            }
            Scalar::Element(a) => {
                a.emit(self);
                self.raw(&[0x8b, 0x10]);
            }
        }
        // EDX is the invariant coefficient. ECX counts elements left.
        self.raw(&[0xb9]);
        self.int(bound);
        self.raw(&[0x44, 0x29, 0xc1]);
        if self.target == Target::Linux {
            self.avx_update(vector_op);
        }
        self.raw(&[0x83, 0xf9, 4, 0x0f, 0x82]);
        let few = self.hole();
        self.raw(&[0x66, 0x0f, 0x6e, 0xd2, 0x66, 0x0f, 0x70, 0xd2, 0]);
        self.raw(&[0x45, 0x85, 0xff, 0x0f, 0x84]);
        let baseline = self.hole();
        let full = self.bytes.len();
        self.raw(&[0xf3, 0x0f, 0x6f, 0x06, 0x66, 0x0f, 0x38, 0x40, 0xc2]);
        self.sse_combine(vector_op, full);
        self.raw(&[0xe9]);
        let tail = self.hole();
        self.here(baseline);
        let start = self.bytes.len();
        self.raw(&[
            0xf3, 0x0f, 0x6f, 0x06, 0x66, 0x0f, 0x70, 0xc8, 0xf5, 0x66, 0x0f, 0xf4, 0xc2, 0x66,
            0x0f, 0xf4, 0xca, 0x66, 0x0f, 0x70, 0xc0, 0x88, 0x66, 0x0f, 0x70, 0xc9, 0x88, 0x66,
            0x0f, 0x62, 0xc1,
        ]);
        self.sse_combine(vector_op, start);
        self.here(tail);
        self.here(few);
        self.raw(&[0x85, 0xc9, 0x0f, 0x84]);
        let empty = self.hole();
        let remainder = self.bytes.len();
        self.raw(&[
            0x8b, 0x06, 0x0f, 0xaf, 0xc2, scalar_op, 0x07, 0x48, 0x83, 0xc6, 4, 0x48, 0x83, 0xc7,
            4, 0xff, 0xc9, 0x0f, 0x85,
        ]);
        let again = self.hole();
        self.patch(again, remainder);
        self.here(empty);
        self.raw(&[0xc7]);
        self.frame_offset(idx);
        self.int(bound);
        self.here(done);
        Some(())
    }
}
