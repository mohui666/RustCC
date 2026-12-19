//! Lower counted byte-array loops whose only memory reference is a known
//! global. Locals cannot alias the array. The frontend creates private
//! labels for the test, step and body, so no outside branch enters them.
use super::patterns::{Action, ByteLoop, Limit};
use super::*;
use crate::compiler::ir::Op;

impl Encoder {
    pub(super) fn indexed_loop(&mut self, ops: &[Op]) -> Option<usize> {
        let ByteLoop {
            index,
            base,
            bound,
            stride,
            action,
            len,
        } = ByteLoop::parse(ops)?;
        // RDI = base, EAX = index, ESI = bound, ECX = stride, EDX = sum.
        self.global(base);
        self.raw(&[0x48, 0x89, 0xc7]);
        match bound {
            Limit::Constant(n) => {
                self.raw(&[0xbe]);
                self.int(n as i32);
            }
            Limit::Local(n) => {
                self.load(K::U, Some(n));
                self.raw(&[0x89, 0xc6]);
            }
        }
        if let Some(slot) = stride {
            self.load(K::U, Some(slot));
            self.raw(&[0x89, 0xc1]);
        }
        if let Action::Count { slot, .. } = action {
            self.load(K::U, Some(slot));
            self.raw(&[0x89, 0xc2]);
        }
        self.load(K::U, Some(index));
        self.raw(&[0x39, 0xf0, 0x0f, 0x83]); // cmp eax,esi; jae
        let done = self.hole();
        if let (None, Action::Fill(value)) = (stride, action) {
            self.raw(&[
                0x48, 0x01, 0xc7, 0x89, 0xf1, 0x29, 0xc1, // rdi += i; ecx = n - i
                0xb0, value, 0xf3, 0xaa, 0x89, 0xf0, // rep stosb; eax = n
            ]);
        } else {
            let mut no_tail = None;
            if let (None, Action::Count { byte, invert, .. }) = (stride, action)
                && bound.possible(16)
            {
                no_tail = Some(self.count_blocks(byte, invert, bound.possible(64)));
            }
            let begin = self.bytes.len();
            match action {
                Action::Fill(value) => self.raw(&[0xc6, 0x04, 0x07, value]),
                Action::Count {
                    byte: 0, invert, ..
                } => {
                    // CF reports a zero byte after comparing with 1.
                    self.raw(&[0x80, 0x3c, 0x07, 1, 0x83]);
                    self.raw(if invert { &[0xda, 0xff] } else { &[0xd2, 0] });
                }
                Action::Count { byte, invert, .. } => self.raw(&[
                    0x45,
                    0x31,
                    0xc0,
                    0x80,
                    0x3c,
                    0x07,
                    byte,
                    0x41,
                    0x0f,
                    0x94 + u8::from(invert),
                    0xc0, // sete/setne r8b
                    0x44,
                    0x01,
                    0xc2, // add edx,r8d
                ]),
            }
            self.raw(if stride.is_some() {
                &[0x01, 0xc8]
            } else {
                &[0xff, 0xc0]
            });
            self.raw(&[0x39, 0xf0, 0x0f, 0x82]);
            let repeat = self.hole();
            self.patch(repeat, begin);
            if let Some(skip) = no_tail {
                self.here(skip);
            }
        }
        self.here(done);
        self.raw(&[0x89]);
        self.frame_offset(index);
        if let Action::Count { slot, .. } = action {
            self.raw(&[0x89, 0xd0, 0x89]);
            self.frame_offset(slot);
        }
        Some(len)
    }

    // PCMPEQB yields -1 for a match. Accumulate up to four masks per
    // unsigned byte, then widen with PSADBW. Test the remaining length
    // before subtracting from an unsigned bound to avoid underflow.
    fn count_blocks(&mut self, byte: u8, invert: bool, bulk: bool) -> usize {
        self.raw(&[0x89, 0xf1, 0x29, 0xc1, 0x83, 0xf9, 16, 0x0f, 0x82]);
        let short = self.hole();
        self.raw(&[0x66, 0x0f, 0xef, 0xc0, 0x66, 0x0f, 0xef, 0xdb]); // clear xmm0, xmm3
        let compare = if byte == 0 {
            0xc8
        } else {
            self.raw(&[
                0xb9, byte, byte, byte, byte, 0x66, 0x0f, 0x6e, 0xe1, 0x66, 0x0f, 0x70, 0xe4, 0,
            ]);
            0xcc
        };
        if invert {
            self.raw(&[0x29, 0xc2]); // sum -= first
        }
        for width in [64u8, 16] {
            if !bulk && width == 64 {
                continue;
            }
            self.raw(&[0x89, 0xf1, 0x29, 0xc1, 0x83, 0xf9, width, 0x0f, 0x82]);
            let next = self.hole();
            self.raw(&[0x8d, 0x4e, 0u8.wrapping_sub(width)]); // ecx = n - width
            let block = self.bytes.len();
            self.raw(&[0x66, 0x0f, 0xef, 0xd2]); // pxor xmm2,xmm2
            for off in (0..width).step_by(16) {
                self.raw(&[
                    0xf3, 0x0f, 0x6f, 0x4c, 0x07, off, // movdqu xmm1,[rdi+rax+off]
                    0x66, 0x0f, 0x74, compare, // pcmpeqb
                    0x66, 0x0f, 0xf8, 0xd1, // psubb xmm2,xmm1
                ]);
            }
            self.raw(&[
                0x66, 0x0f, 0xf6, 0xd0, 0x66, 0x0f, 0xd4, 0xda, // psadbw; paddq
                0x83, 0xc0, width, 0x39, 0xc8, 0x0f, 0x86,
            ]);
            let again = self.hole();
            self.patch(again, block);
            self.here(next);
        }
        self.raw(&[
            0x0f, 0x12, 0xcb, 0x66, 0x0f, 0xd4, 0xd9, 0x66, 0x0f, 0x7e, 0xd9,
        ]); // fold two lanes
        if invert {
            self.raw(&[0x01, 0xc2, 0x29, 0xca]); // sum += end - matches
        } else {
            self.raw(&[0x01, 0xca]);
        }
        self.raw(&[0x39, 0xf0, 0x0f, 0x83]);
        let done = self.hole();
        self.here(short);
        done
    }
}
