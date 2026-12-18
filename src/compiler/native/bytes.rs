//! Emit byte operations using baseline x86-64 instructions. Loads and
//! stores have the same bounds as the C operation, including short tails.
use super::*;

impl Encoder {
    fn short_branch(&mut self, op: u8) -> usize {
        self.raw(&[op, 0]);
        self.bytes.len() - 1
    }
    fn forward(&mut self, field: usize) {
        self.bytes[field] = i8::try_from(self.bytes.len() - field - 1).unwrap() as u8;
    }
    fn back(&mut self, op: u8, start: usize) {
        let n = self.bytes.len() + 2 - start;
        self.raw(&[op, i8::try_from(-(n as isize)).unwrap() as u8]);
    }
    fn broadcast_al(&mut self) {
        // Zero extend AL, repeat the byte four times in EDX, then PSHUFD.
        self.raw(&[
            0x0f, 0xb6, 0xd0, 0x69, 0xd2, 1, 1, 1, 1, 0x66, 0x0f, 0x6e, 0xc2, 0x66, 0x0f, 0x70,
            0xc0, 0,
        ]);
    }
    pub(super) fn byte_operation(&mut self, op: Bytes) {
        match op {
            Bytes::Copy | Bytes::Move | Bytes::Fill => self.copy_blocks(op),
            Bytes::Compare | Bytes::Find | Bytes::Length => self.search_blocks(op),
        }
    }
    fn copy_blocks(&mut self, op: Bytes) {
        let fill = op == Bytes::Fill;
        self.raw(&[0x59, if fill { 0x58 } else { 0x5e }, 0x5f, 0x57]);
        let done = if op == Bytes::Move {
            // If (dst-src) >= count the ranges are safe for forward copy.
            self.raw(&[0x48, 0x89, 0xfa, 0x48, 0x29, 0xf2, 0x48, 0x39, 0xca]);
            let forward = self.short_branch(0x73);
            self.raw(&[0x48, 0x83, 0xf9, 64]);
            let tail = self.short_branch(0x72);
            let start = self.bytes.len();
            self.raw(&[0x48, 0x83, 0xe9, 64]);
            for d in [48, 32, 16, 0] {
                self.raw(&[
                    0xf3, 0x0f, 0x6f, 0x44, 0x0e, d, 0xf3, 0x0f, 0x7f, 0x44, 0x0f, d,
                ]);
            }
            self.raw(&[0x48, 0x83, 0xf9, 64]);
            self.back(0x73, start);
            self.forward(tail);
            // Direction flag is restored before leaving the instruction.
            self.raw(&[
                0x48, 0x8d, 0x74, 0x0e, 0xff, 0x48, 0x8d, 0x7c, 0x0f, 0xff, 0xfd, 0xf3, 0xa4, 0xfc,
            ]);
            let done = self.short_branch(0xeb);
            self.forward(forward);
            Some(done)
        } else {
            None
        };
        self.raw(&[0x48, 0x83, 0xf9, 64]);
        let tail = self.short_branch(0x72);
        if fill {
            self.broadcast_al();
        }
        let start = self.bytes.len();
        for d in [0, 16, 32, 48] {
            if !fill {
                self.raw(&[0xf3, 0x0f, 0x6f, 0x46, d]);
            }
            self.raw(&[0xf3, 0x0f, 0x7f, 0x47, d]);
        }
        if !fill {
            self.raw(&[0x48, 0x83, 0xc6, 64]);
        }
        self.raw(&[
            0x48, 0x83, 0xc7, 64, 0x48, 0x83, 0xe9, 64, 0x48, 0x83, 0xf9, 64,
        ]);
        self.back(0x73, start);
        self.forward(tail);
        self.raw(&[0xf3, if fill { 0xaa } else { 0xa4 }]);
        if let Some(p) = done {
            self.forward(p);
        }
    }
    fn search_blocks(&mut self, op: Bytes) {
        let cmp = op == Bytes::Compare;
        let length = op == Bytes::Length;
        if cmp {
            self.raw(&[0x59, 0x5f, 0x5e]);
        } else if length {
            // R8 saves the initial address, AL and XMM0 are zero.
            self.raw(&[
                0x5f, 0x49, 0x89, 0xf8, 0x31, 0xc0, 0x66, 0x0f, 0xef, 0xc0, 0x48, 0xc7, 0xc1, 0xff,
                0xff, 0xff, 0xff,
            ]);
        } else {
            self.raw(&[0x59, 0x58, 0x5f]);
        }
        let short = if length {
            None
        } else {
            self.raw(&[0x48, 0x83, 0xf9, 16]);
            Some(self.short_branch(0x72))
        };
        let prefix = if !cmp {
            if !length {
                self.broadcast_al();
            }
            // Peel to a 16-byte boundary for a sentinel search. A vector
            // containing the first match then never crosses a page.
            let peel = self.bytes.len();
            self.raw(&[0x40, 0xf6, 0xc7, 15]);
            let aligned = self.short_branch(0x74);
            self.raw(&[0x38, 0x07]);
            let found = self.short_branch(0x74);
            self.raw(&[0x48, 0xff, 0xc7, 0x48, 0xff, 0xc9]);
            self.back(0xeb, peel);
            self.forward(aligned);
            Some(found)
        } else {
            None
        };
        let start = self.bytes.len();
        if !length {
            self.raw(&[0x48, 0x83, 0xf9, 16]);
        }
        let tail = (!length).then(|| self.short_branch(0x72));
        if cmp {
            self.raw(&[0xf3, 0x0f, 0x6f, 0x06]);
        }
        self.raw(&[
            0xf3, 0x0f, 0x6f, 0x0f, 0x66, 0x0f, 0x74, 0xc8, 0x66, 0x0f, 0xd7, 0xd1,
        ]);
        if cmp {
            self.raw(&[0x81, 0xf2, 0xff, 0xff, 0, 0]);
        } else {
            self.raw(&[0x85, 0xd2]);
        }
        let matched = self.short_branch(0x75);
        if cmp {
            self.raw(&[0x48, 0x83, 0xc6, 16]);
        }
        self.raw(&[0x48, 0x83, 0xc7, 16]);
        if !length {
            self.raw(&[0x48, 0x83, 0xe9, 16]);
        }
        self.back(0xeb, start);
        self.forward(matched);
        // The first set bit is the first matching (or unequal) lane.
        self.raw(&[0x0f, 0xbc, 0xd2, 0x48, 0x01, 0xd7]);
        if cmp {
            self.raw(&[0x48, 0x01, 0xd6]);
        }
        if let Some(p) = prefix {
            self.forward(p);
        }
        if length {
            self.raw(&[0x4c, 0x29, 0xc7, 0x57]);
            return;
        }
        let done = self.short_branch(0xeb);
        self.forward(short.unwrap());
        self.forward(tail.unwrap());
        if cmp {
            self.raw(&[0x31, 0xc0, 0xf3, 0xa6]);
            let equal = self.short_branch(0x74);
            self.raw(&[0x48, 0xff, 0xce, 0x48, 0xff, 0xcf]);
            self.forward(done);
            self.raw(&[0x0f, 0xb6, 0x06, 0x0f, 0xb6, 0x17, 0x29, 0xd0, 0x48, 0x98]);
            self.forward(equal);
            self.raw(&[0x50]);
        } else {
            self.raw(&[
                0x48, 0x85, 0xc9, 0x74, 9, 0xf2, 0xae, 0x75, 5, 0x48, 0xff, 0xcf, 0xeb, 2, 0x31,
                0xff,
            ]);
            self.forward(done);
            self.raw(&[0x57]);
        }
    }
}
