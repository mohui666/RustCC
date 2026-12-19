//! Vectorize non-aliasing contiguous integer array updates with runtime SIMD dispatch.
//! Only the innermost subscript varies; compute each row address once.
//! The x86-64 baseline has PMULUDQ for even lanes. A second multiply of
//! the shuffled odd lanes and an unpack recover all four low products.
use super::*;
use crate::compiler::ir::Op;

use super::patterns::{Address, Scalar, VectorUpdate};
impl Address<'_> {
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
impl Encoder {
    // R15D receives CPU capabilities at startup. A whole image can
    // save them with the process inputs and reclaim R15. RustLinux
    // uses only baseline SSE2. AVX requires hardware and OS support for
    // the relevant XCR0 state. Level 3 enables AVX-512F and AVX-512BW.
    pub(super) fn cpu_features(&mut self) {
        // Start with baseline SSE2.
        self.raw(&[0x45, 0x31, 0xff]);
        if self.target == Target::RustLinux {
            return;
        }
        // Ask for the maximum basic leaf before querying extended features.
        self.raw(&[0x31, 0xc0, 0x0f, 0xa2, 0x41, 0x89, 0xc1]); // R9D = max leaf
        self.raw(&[0x6a, 1, 0x58, 0x0f, 0xa2, 0xf7, 0xc1, 0, 0, 8, 0]);
        let basic = self.short_branch(0x74);
        self.raw(&[0x41, 0xff, 0xc7, 0x41, 0x83, 0xf9, 7]); // SSE4.1
        let leaf = self.short_branch(0x72);
        self.raw(&[0x81, 0xe1, 0, 0, 0, 0x18, 0x81, 0xf9, 0, 0, 0, 0x18]);
        let sse = self.short_branch(0x75);
        self.raw(&[
            0x31, 0xc9, 0x0f, 0x01, 0xd0, 0x41, 0x89, 0xc0, 0x83, 0xe0, 6, 0x83, 0xf8, 6,
        ]);
        let state = self.short_branch(0x75);
        self.raw(&[0x6a, 7, 0x58, 0x31, 0xc9, 0x0f, 0xa2, 0xf6, 0xc3, 32]);
        let no_avx2 = self.short_branch(0x74);
        self.raw(&[
            0x41, 0xff, 0xc7, // AVX2
            0x41, 0x80, 0xe0, 0xe0, 0x41, 0x80, 0xf8, 0xe0, // opmask and ZMM state
        ]);
        let ymm = self.short_branch(0x75);
        self.raw(&[0x81, 0xe3, 0, 0, 1, 0x40, 0x81, 0xfb, 0, 0, 1, 0x40]); // leaf 7 EBX[16,30]
        let no_bw = self.short_branch(0x75);
        self.raw(&[0x41, 0xff, 0xc7]);
        for p in [basic, leaf, sse, state, no_avx2, ymm, no_bw] {
            self.forward(p);
        }
    }
    // Branch below the requested instruction set. In a complete image
    // compare the saved byte in place and leave R15 available to callers.
    pub(super) fn cpu_below(&mut self, level: u8) {
        if let Some(base) = self.process {
            self.raw(&[0x80, 0x3d]);
            let at = self.hole();
            // RIP is just beyond the immediate, one byte past the usual
            // displacement origin.
            self.globals.push((at, base + 24 - 1));
            self.raw(&[level]);
        } else {
            self.raw(&[0x41, 0x83, 0xff, level]);
        }
        self.raw(&[0x0f, 0x82]);
    }
    fn avx_update(&mut self, op: u8) {
        self.cpu_below(2);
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
    pub(super) fn vector_update(&mut self, code: &[Op], idx: usize, bound: i32) -> Option<()> {
        let VectorUpdate {
            out,
            src,
            factor,
            op,
        } = VectorUpdate::parse(code, idx)?;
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
        if self.target.is_linux() {
            self.avx_update(vector_op);
        }
        self.raw(&[0x83, 0xf9, 4, 0x0f, 0x82]);
        let few = self.hole();
        self.raw(&[0x66, 0x0f, 0x6e, 0xd2, 0x66, 0x0f, 0x70, 0xd2, 0]);
        self.cpu_below(1);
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
