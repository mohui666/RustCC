//! Byte operations with SSE2 fallback and runtime-selected AVX2/AVX-512 loops. Loads and
//! stores have the same bounds as the C operation, including short tails.
use super::*;

impl Encoder {
    pub(super) fn short_branch(&mut self, op: u8) -> usize {
        self.raw(&[op, 0]);
        self.bytes.len() - 1
    }
    pub(super) fn forward(&mut self, field: usize) {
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
            Bytes::Copy | Bytes::Move | Bytes::Fill => self.copy_blocks(op, false),
            Bytes::Compare | Bytes::Find | Bytes::Length => self.search_blocks(op, false),
        }
    }
    // Small comparisons use the incoming RAX, RCX and RDX directly.
    // Visit the first differing word in address order. An overlapping
    // second window only rechecks bytes known to compare equal.
    fn compare_short(&mut self) {
        self.raw(&[0x48, 0x83, 0xfa, 16, 0x0f, 0x83]);
        let bulk = self.hole();
        self.raw(&[0x83, 0xfa, 4]);
        let tiny = self.short_branch(0x72);
        self.raw(&[0x83, 0xfa, 8]);
        let narrow = self.short_branch(0x72);
        let mut found = [[0; 2]; 2];
        let mut equal = [0; 3];
        for (i, width) in [8, 4].into_iter().enumerate() {
            if width == 4 {
                self.forward(narrow);
            }
            for tail in [false, true] {
                if tail {
                    self.raw(&[0x83, 0xea, width, 0x48, 0x01, 0xd0, 0x48, 0x01, 0xd1]);
                }
                if width == 8 {
                    self.raw(&[0x48]);
                }
                self.raw(&[0x8b, 0x38]);
                if width == 8 {
                    self.raw(&[0x48]);
                }
                self.raw(&[0x33, 0x39]);
                found[i][tail as usize] = self.short_branch(0x75);
            }
            equal[i] = self.short_branch(0xeb);
        }
        self.forward(tiny);
        self.raw(&[0x85, 0xd2]);
        equal[2] = self.short_branch(0x74);
        self.raw(&[0x31, 0xff]);
        let start = self.bytes.len();
        self.raw(&[0x40, 0x8a, 0x34, 0x38, 0x40, 0x3a, 0x34, 0x39]);
        let byte = self.short_branch(0x75);
        self.raw(&[0xff, 0xc7, 0x39, 0xd7]);
        self.back(0x72, start);
        for at in equal {
            self.forward(at);
        }
        self.raw(&[0x31, 0xc0, 0xc3]);
        for at in found.into_iter().flatten() {
            self.forward(at);
        }
        self.raw(&[0x48, 0x0f, 0xbc, 0xff, 0xc1, 0xef, 3]); // bsf; shr by 3
        self.forward(byte);
        let diff = self.bytes.len();
        self.raw(&[
            0x0f, 0xb6, 0x04, 0x38, 0x0f, 0xb6, 0x14, 0x39, 0x29, 0xd0, 0x48, 0x98, 0xc3,
        ]);
        self.here(bulk);
        self.raw(&[0x48, 0x81, 0xfa, 0, 1, 0, 0]);
        let many = self.short_branch(0x73);
        // Keep the displacement to the last valid window in RDX.
        // It can become negative after advancing across the final bytes.
        self.raw(&[0x83, 0xea, 16]);
        let block = self.bytes.len();
        let mut first = None;
        for last in [false, true] {
            if last {
                self.raw(&[
                    0x48, 0x83, 0xc0, 16, 0x48, 0x83, 0xc1, 16, 0x48, 0x83, 0xea, 16,
                ]);
                self.back(0x77, block); // ja
                self.raw(&[0x48, 0x01, 0xd0, 0x48, 0x01, 0xd1]);
            }
            self.raw(&[
                0xf3, 0x0f, 0x6f, 0x00, 0xf3, 0x0f, 0x6f, 0x09, 0x66, 0x0f, 0x74, 0xc1, 0x66, 0x0f,
                0xd7, 0xf8, 0x81, 0xf7, 0xff, 0xff, 0, 0,
            ]);
            if !last {
                first = Some(self.short_branch(0x75));
            }
        }
        let same = self.short_branch(0x74);
        self.forward(first.unwrap());
        self.raw(&[0x0f, 0xbc, 0xff]);
        self.back(0xeb, diff);
        self.forward(same);
        self.raw(&[0x31, 0xc0, 0xc3]);
        self.forward(many);
    }
    pub(super) fn byte_entry(&mut self, op: Bytes) {
        // Arguments arrive in RAX,RCX,RDX. Place them in the same
        // registers used by the stack form without a call frame.
        if op == Bytes::Compare {
            self.compare_short();
            self.raw(&[0x48, 0x89, 0xc6, 0x48, 0x89, 0xcf]);
        } else {
            self.raw(&[0x48, 0x89, 0xc7]);
            if op != Bytes::Length {
                self.raw(&[
                    0x48,
                    0x89,
                    if matches!(op, Bytes::Fill | Bytes::Find) {
                        0xc8
                    } else {
                        0xce
                    },
                ]);
            }
        }
        if op != Bytes::Length {
            self.raw(&[0x48, 0x89, 0xd1]);
        }
        match op {
            Bytes::Copy | Bytes::Move | Bytes::Fill => self.copy_blocks(op, true),
            _ => self.search_blocks(op, true),
        }
        self.raw(&[0x58, 0xc3]);
    }
    fn copy_blocks(&mut self, op: Bytes, regs: bool) {
        let fill = op == Bytes::Fill;
        if !regs {
            self.raw(&[0x59, if fill { 0x58 } else { 0x5e }, 0x5f]);
        }
        self.raw(&[0x57, 0x48, 0x83, 0xf9, 64, 0x0f, 0x82]);
        let small = self.hole();
        let fast = (self.target != Target::RustLinux)
            .then(|| [self.avx_copy(op, true), self.avx_copy(op, false)]);
        let mut descending = None;
        if op == Bytes::Move {
            // Only positive overlap requires descending stores.
            self.raw(&[0x48, 0x89, 0xfa, 0x48, 0x29, 0xf2, 0x48, 0x39, 0xca]);
            let forward = self.short_branch(0x73);
            let start = self.bytes.len();
            self.raw(&[0x48, 0x83, 0xe9, 64]);
            for d in [48, 32, 16, 0] {
                self.raw(&[
                    0xf3, 0x0f, 0x6f, 0x44, 0x0e, d, 0xf3, 0x0f, 0x7f, 0x44, 0x0f, d,
                ]);
            }
            self.raw(&[0x48, 0x83, 0xf9, 64]);
            self.back(0x73, start);
            descending = Some(self.short_branch(0xeb));
            self.forward(forward);
        }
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
        if let Some(p) = descending {
            self.forward(p);
        }
        self.here(small);
        if fill {
            self.raw(&[0xf3, 0xaa]);
        } else {
            self.copy_tail();
        }
        if let Some(jumps) = fast {
            for jump in jumps {
                self.here(jump);
            }
        }
    }
    // For a partial block load the first and last windows in their
    // entirety before either store. This also handles a backwards cut
    // without setting DF or invoking backwards REP MOVSB.
    fn copy_tail(&mut self) {
        self.raw(&[0x48, 0x83, 0xf9, 32]);
        let smaller = self.short_branch(0x76);
        self.raw(&[
            0xf3, 0x0f, 0x6f, 0x06, 0xf3, 0x0f, 0x6f, 0x4e, 16, 0xf3, 0x0f, 0x6f, 0x54, 0x0e, 0xe0,
            0xf3, 0x0f, 0x6f, 0x5c, 0x0e, 0xf0,
        ]);
        self.raw(&[
            0xf3, 0x0f, 0x7f, 0x07, 0xf3, 0x0f, 0x7f, 0x4f, 16, 0xf3, 0x0f, 0x7f, 0x54, 0x0f, 0xe0,
            0xf3, 0x0f, 0x7f, 0x5c, 0x0f, 0xf0, 0xe9,
        ]);
        let wide = self.hole();
        self.forward(smaller);
        let mut exits = [0; 3];
        for (i, n) in [16u8, 8, 4].into_iter().enumerate() {
            self.raw(&[0x48, 0x83, 0xf9, n]);
            let short = self.short_branch(0x72);
            let tail = n.wrapping_neg();
            if n == 16 {
                self.raw(&[
                    0xf3, 0x0f, 0x6f, 0x06, 0xf3, 0x0f, 0x6f, 0x4c, 0x0e, tail, 0xf3, 0x0f, 0x7f,
                    0x07, 0xf3, 0x0f, 0x7f, 0x4c, 0x0f, tail,
                ]);
            } else {
                for (op, addr) in [(0x8b, 6), (0x89, 7)] {
                    if n == 8 {
                        self.raw(&[0x48]);
                    }
                    self.raw(&[op, addr]);
                    if n == 8 {
                        self.raw(&[0x48]);
                    }
                    self.raw(&[op, 0x54, 8 + addr, tail]);
                }
            }
            exits[i] = self.short_branch(0xeb);
            self.forward(short);
        }
        self.raw(&[0x85, 0xc9]);
        let zero = self.short_branch(0x74);
        self.raw(&[0x89, 0xca, 0xd1, 0xea]); // EDX = n / 2
        self.raw(&[
            0x8a, 0x06, 0x44, 0x8a, 0x44, 0x0e, 0xff, 0x44, 0x8a, 0x0c, 0x16, 0x88, 0x07, 0x44,
            0x88, 0x44, 0x0f, 0xff, 0x44, 0x88, 0x0c, 0x17,
        ]);
        self.forward(zero);
        for p in exits {
            self.forward(p);
        }
        self.here(wide);
    }
    // Read the first 32 bytes in parallel when they fit within a page.
    // Otherwise start at a 16-byte boundary and mask off preceding bytes.
    fn string_length(&mut self) {
        self.raw(&[
            0x49, 0x89, 0xf8, 0x89, 0xf9, 0x81, 0xe1, 0xff, 0x0f, 0, 0, 0x81, 0xf9, 0xe0, 0x0f, 0,
            0,
        ]);
        let border = self.short_branch(0x77);
        self.raw(&[
            0xf3, 0x0f, 0x6f, 0x0f, 0xf3, 0x0f, 0x6f, 0x57, 16, 0x66, 0x0f, 0xef, 0xc0, 0x66, 0x0f,
            0x74, 0xc8, 0x66, 0x0f, 0x74, 0xd0, 0x66, 0x0f, 0xd7, 0xc1, 0x66, 0x0f, 0xd7, 0xd2,
            0xc1, 0xe2, 16, 0x09, 0xd0,
        ]);
        let early = self.short_branch(0x75);
        self.raw(&[0x48, 0x83, 0xc7, 32, 0x48, 0x83, 0xe7, 0xf0]);
        let aligned = self.short_branch(0xeb);
        self.forward(border);
        self.raw(&[
            0x83, 0xe1, 15, 0x48, 0x83, 0xe7, 0xf0, 0x66, 0x0f, 0xef, 0xc0, 0x66, 0x0f, 0x74, 0x07,
            0x66, 0x0f, 0xd7, 0xc0, 0xd3, 0xe8, 0x85, 0xc0,
        ]);
        let head = self.short_branch(0x75);
        let start = self.bytes.len();
        self.raw(&[0x48, 0x83, 0xc7, 16]);
        self.forward(aligned);
        self.raw(&[
            0x66, 0x0f, 0xef, 0xc0, 0x66, 0x0f, 0x74, 0x07, 0x66, 0x0f, 0xd7, 0xc0, 0x85, 0xc0,
        ]);
        self.back(0x74, start);
        self.raw(&[0x4c, 0x29, 0xc7]); // RDI -= s
        let found = self.short_branch(0xeb);
        self.forward(head);
        self.forward(early);
        self.raw(&[0x31, 0xff]);
        self.forward(found);
        self.raw(&[0x0f, 0xbc, 0xc0, 0x48, 0x01, 0xf8, 0x50]);
    }
    fn search_blocks(&mut self, op: Bytes, regs: bool) {
        let cmp = op == Bytes::Compare;
        if op == Bytes::Length {
            if !regs {
                self.raw(&[0x5f]);
            }
            self.string_length();
            return;
        }
        if !regs {
            if cmp {
                self.raw(&[0x59, 0x5f, 0x5e]);
            } else {
                self.raw(&[0x59, 0x58, 0x5f]);
            }
        }
        let fast = (self.target != Target::RustLinux).then(|| {
            self.raw(&[0x48, 0x81, 0xf9, 128, 0, 0, 0, 0x0f, 0x82]);
            let small = self.hole();
            let exits = [self.avx_search(cmp, true), self.avx_search(cmp, false)];
            self.here(small);
            exits
        });
        self.raw(&[0x48, 0x83, 0xf9, 16, 0x0f, 0x82]);
        let short = self.hole();
        if !cmp {
            self.broadcast_al();
        }
        let start = self.bytes.len();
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
        self.raw(&[0x48, 0x83, 0xc7, 16, 0x48, 0x83, 0xe9, 16, 0x0f, 0x84]);
        let empty = self.hole();
        self.raw(&[0x48, 0x83, 0xf9, 16]);
        self.back(0x73, start);
        // The final window may overlap a previously exhausted block.
        if cmp {
            self.raw(&[0x48, 0x8d, 0x74, 0x0e, 0xf0]);
        }
        self.raw(&[0x48, 0x8d, 0x7c, 0x0f, 0xf0, 0xb9, 16, 0, 0, 0]);
        self.back(0xeb, start);
        self.forward(matched);
        self.raw(&[0x0f, 0xbc, 0xd2, 0xe9]);
        let found = self.hole();
        self.here(short);
        self.raw(&[0x83, 0xf9, 4, 0x0f, 0x82]);
        let tiny = self.hole();
        if !cmp {
            self.broadcast_al();
        }
        self.raw(&[0x83, 0xf9, 8]);
        let small = self.short_branch(0x72);
        self.search_pair(cmp, 8);
        let first = self.short_branch(0xeb);
        self.forward(small);
        self.search_pair(cmp, 4);
        self.forward(first);
        // EDX is the lane mask, EAX is the width of one window.
        self.raw(&[0x85, 0xd2]);
        let clear = self.short_branch(0x74);
        self.raw(&[
            0x0f, 0xbc, 0xd2, 0x29, 0xc1, 0x29, 0xc1, 0x01, 0xd1, 0x39, 0xc2, 0x0f, 0x43, 0xd1,
        ]);
        let hit = self.short_branch(0xeb);
        self.here(tiny);
        self.raw(&[0x31, 0xd2, 0x85, 0xc9]);
        let zero = self.short_branch(0x74);
        let scan = self.bytes.len();
        if cmp {
            self.raw(&[0x8a, 0x04, 0x16]);
        }
        self.raw(&[0x38, 0x04, 0x17]);
        let single = self.short_branch(if cmp { 0x75 } else { 0x74 });
        self.raw(&[0xff, 0xc2, 0x39, 0xca]);
        self.back(0x72, scan);
        self.here(empty);
        self.forward(zero);
        self.forward(clear);
        self.raw(&[0x31, 0xc0]);
        let done = self.short_branch(0xeb);
        self.forward(hit);
        self.forward(single);
        self.here(found);
        if cmp {
            self.raw(&[
                0x0f, 0xb6, 0x04, 0x16, 0x0f, 0xb6, 0x14, 0x17, 0x29, 0xd0, 0x48, 0x98,
            ]);
        } else {
            self.raw(&[0x48, 0x8d, 0x04, 0x17]);
        }
        self.forward(done);
        self.raw(&[0x50]);
        if let Some(jumps) = fast {
            for j in jumps {
                self.here(j);
            }
        }
    }

    // Pack the first and last words in address order in an XMM register.
    // Select the earliest byte with PMOVMSKB, ignoring duplicated lanes.
    fn search_pair(&mut self, cmp: bool, n: u8) {
        for (reg, base) in [(0u8, 6u8), (1, 7)] {
            if reg == 0 && !cmp {
                continue;
            }
            let field = reg << 3;
            if n == 8 {
                self.raw(&[
                    0xf3,
                    0x0f,
                    0x7e,
                    field | base,
                    0x0f,
                    0x16,
                    0x44 | field,
                    8 + base,
                    0xf8,
                ]);
            } else {
                self.raw(&[
                    0x66,
                    0x0f,
                    0x6e,
                    field | base,
                    0x66,
                    0x0f,
                    0x6e,
                    0x54,
                    8 + base,
                    0xfc,
                    0x66,
                    0x0f,
                    0x62,
                    0xc2 | field,
                ]);
            }
        }
        self.raw(&[0x66, 0x0f, 0x74, 0xc8, 0x66, 0x0f, 0xd7, 0xd1]);
        if cmp {
            self.raw(&[0xf7, 0xd2]);
        }
        self.raw(&[
            0x0f,
            if n == 8 { 0xb7 } else { 0xb6 },
            0xd2,
            0xb8,
            n,
            0,
            0,
            0,
        ]);
    }

    // Width applies to both instruction selection and EVEX compressed
    // displacements. A displacement unit always means one vector.
    fn vector_transfer(&mut self, wide: bool, store: bool, reg: u8, index: Option<u8>, lane: i8) {
        if wide {
            self.raw(&[0x62, if reg >= 8 { 0x71 } else { 0xf1 }, 0xfe, 0x48]);
        } else {
            self.raw(&[0xc5, if reg >= 8 { 0x7e } else { 0xfe }]);
        }
        self.raw(&[if store { 0x7f } else { 0x6f }]);
        let base = 6 + u8::from(store);
        let mode = (if lane == 0 { 0 } else { 0x40 }) | ((reg & 7) << 3);
        if let Some(i) = index {
            self.raw(&[mode | 4, base | (i << 3)]);
        } else {
            self.raw(&[mode | base]);
        }
        if lane != 0 {
            self.raw(&[if wide { lane } else { lane * 32 } as u8]);
        }
    }
    fn buffer_guard(&mut self, wide: bool, min: i32) -> [usize; 2] {
        self.raw(&[0x48, 0x81, 0xf9]);
        self.int(min);
        self.raw(&[0x0f, 0x82]);
        let small = self.hole();
        self.cpu_below(if wide { 3 } else { 2 });
        [small, self.hole()]
    }
    fn broadcast(&mut self, wide: bool) {
        if wide {
            self.raw(&[0x62, 0xf2, 0x7d, 0x48, 0x7a, 0xc0]);
        } else {
            self.raw(&[0xc5, 0xf9, 0x6e, 0xc0, 0xc4, 0xe2, 0x7d, 0x78, 0xc0]);
        }
    }
    fn avx_copy(&mut self, op: Bytes, wide: bool) -> usize {
        let width = if wide { 64i32 } else { 32 };
        let block = 4 * width;
        let fallback = self.buffer_guard(wide, block);
        let fill = op == Bytes::Fill;
        if fill {
            self.broadcast(wide);
        }
        let mut backward_end = None;
        if op == Bytes::Move {
            // Only positive overlap needs descending stores. Save the
            // unaligned suffix and the first whole block before stores.
            self.raw(&[
                0x48, 0x89, 0xfa, 0x48, 0x29, 0xf2, 0x48, 0x39, 0xca, 0x0f, 0x83,
            ]);
            let forward = self.hole();
            self.vector_transfer(wide, false, 8, Some(1), -1);
            for lane in 0..4 {
                self.vector_transfer(wide, false, lane + 4, None, lane as i8);
            }
            self.raw(&[
                0x48,
                0x8d,
                0x14,
                0x0f,
                0x48,
                0x83,
                0xe2,
                (-width) as u8,
                0x48,
                0x29,
                0xfa,
            ]);
            self.raw(&[0x48, 0x81, 0xfa]);
            self.int(block);
            let finish = self.short_branch(0x76);
            let start = self.bytes.len();
            self.raw(&[0x48, 0x81, 0xea]);
            self.int(block);
            self.vector_group(wide, false);
            self.raw(&[0x48, 0x81, 0xfa]);
            self.int(block);
            self.back(0x77, start);
            self.forward(finish);
            for lane in 0..4 {
                self.vector_transfer(wide, true, lane + 4, None, lane as i8);
            }
            self.vector_transfer(wide, true, 8, Some(1), -1);
            self.raw(&[0xe9]);
            backward_end = Some(self.hole());
            self.here(forward);
        }
        self.raw(&[0x48, 0x81, 0xe9]);
        self.int(block);
        if !fill {
            self.vector_transfer(wide, false, 8, None, 0);
            for lane in 0..4 {
                self.vector_transfer(wide, false, lane + 4, Some(1), lane as i8);
            }
        }
        self.raw(&[
            0x89,
            0xfa,
            0xf7,
            0xda,
            0x83,
            0xe2,
            width as u8 - 1,
            0x48,
            0x39,
            0xca,
        ]);
        let finish = self.short_branch(0x73);
        let start = self.bytes.len();
        self.vector_group(wide, fill);
        self.raw(&[0x48, 0x81, 0xc2]);
        self.int(block);
        self.raw(&[0x48, 0x39, 0xca]);
        self.back(0x72, start);
        self.forward(finish);
        for lane in 0..4 {
            self.vector_transfer(
                wide,
                true,
                if fill { 0 } else { lane + 4 },
                Some(1),
                lane as i8,
            );
        }
        self.vector_transfer(wide, true, if fill { 0 } else { 8 }, None, 0);
        if let Some(done) = backward_end {
            self.here(done);
        }
        self.raw(&[0xc5, 0xf8, 0x77, 0xe9]);
        let done = self.hole();
        for pos in fallback {
            self.here(pos);
        }
        done
    }
    fn vector_group(&mut self, wide: bool, fill: bool) {
        if !fill {
            for lane in 0..4 {
                self.vector_transfer(wide, false, lane, Some(2), lane as i8);
            }
        }
        for lane in 0..4 {
            self.vector_transfer(wide, true, if fill { 0 } else { lane }, Some(2), lane as i8);
        }
    }
    fn avx_search(&mut self, cmp: bool, wide: bool) -> usize {
        self.cpu_below(if wide { 3 } else { 2 });
        let fallback = self.hole();
        if !cmp {
            self.broadcast(wide);
        }
        let start = self.bytes.len();
        if wide {
            // K1:K2 hold one bit per byte, set on a hit or inequality.
            if cmp {
                self.vector_transfer(true, false, 1, None, 0);
                self.vector_transfer(true, false, 2, None, 1);
                self.raw(&[
                    0x62, 0xf3, 0x75, 0x48, 0x3f, 0x0f, 0x04, 0x62, 0xf3, 0x6d, 0x48, 0x3f, 0x57,
                    0x01, 0x04,
                ]);
            } else {
                self.raw(&[
                    0x62, 0xf1, 0x7d, 0x48, 0x74, 0x0f, 0x62, 0xf1, 0x7d, 0x48, 0x74, 0x57, 0x01,
                ]);
            }
            self.raw(&[0xc4, 0xe1, 0xf8, 0x98, 0xca]); // kortestq k1,k2
        } else {
            for reg in 1..=4 {
                if cmp {
                    self.vector_transfer(false, false, reg, None, (reg - 1) as i8);
                }
                self.raw(&[
                    0xc5,
                    if cmp { 0xfd ^ (reg << 3) } else { 0xfd },
                    0x74,
                    0x47 | (reg << 3),
                    (reg - 1) * 32,
                ]);
            }
            let op = if cmp { 0xdb } else { 0xeb };
            self.raw(&[
                0xc5, 0xf5, op, 0xea, 0xc5, 0xe5, op, 0xf4, 0xc5, 0xd5, op, 0xee,
            ]);
            self.ymm_mask(5, cmp);
        }
        let found = self.short_branch(0x75);
        if cmp {
            self.raw(&[0x48, 0x83, 0xee, 128]);
        }
        self.raw(&[0x48, 0x83, 0xef, 128, 0x48, 0x83, 0xc1, 128]);
        let empty = self.short_branch(0x74);
        self.raw(&[0x48, 0x81, 0xf9, 128, 0, 0, 0]);
        self.back(0x73, start);
        // Inspect the last 128 bytes in bounds. The overlapping prefix
        // was already proven nonmatching by the loop.
        if cmp {
            self.raw(&[0x48, 0x8d, 0x74, 0x0e, 0x80]);
        }
        self.raw(&[0x48, 0x8d, 0x7c, 0x0f, 0x80, 0xb9, 128, 0, 0, 0, 0xe9]);
        let again = self.hole();
        self.patch(again, start);
        self.forward(empty);
        self.raw(&[0x31, 0xc0, 0x50, 0xe9]);
        let end = self.hole();
        self.forward(found);
        if wide {
            self.raw(&[0xc4, 0xe1, 0xfb, 0x93, 0xd1, 0xc4, 0xe1, 0xfb, 0x93, 0xc2]);
        } else {
            self.raw(&[
                0xc5, 0xfd, 0xd7, 0xd1, 0xc5, 0xfd, 0xd7, 0xca, 0xc5, 0xfd, 0xd7, 0xc3, 0xc5, 0x7d,
                0xd7, 0xc4, 0x48, 0xc1, 0xe1, 32, 0x49, 0xc1, 0xe0, 32, 0x48, 0x09, 0xca, 0x4c,
                0x09, 0xc0,
            ]);
            if cmp {
                self.raw(&[0x48, 0xf7, 0xd2, 0x48, 0xf7, 0xd0]);
            }
        }
        // At least one mask is nonempty, prefer the lower half.
        self.raw(&[
            0x48, 0x0f, 0xbc, 0xc0, 0x83, 0xc0, 64, 0x48, 0x0f, 0xbc, 0xd2, 0x0f, 0x44, 0xd0,
        ]);
        if cmp {
            self.raw(&[
                0x0f, 0xb6, 0x04, 0x16, 0x0f, 0xb6, 0x14, 0x17, 0x29, 0xd0, 0x48, 0x98, 0x50,
            ]);
        } else {
            self.raw(&[0x48, 0x01, 0xd7, 0x57]);
        }
        self.here(end);
        self.raw(&[0xc5, 0xf8, 0x77, 0xe9]);
        let done = self.hole();
        self.here(fallback);
        done
    }
    fn ymm_mask(&mut self, reg: u8, cmp: bool) {
        self.raw(&[0xc5, 0xfd, 0xd7, 0xd0 | reg]);
        if cmp {
            self.raw(&[0x83, 0xf2, 0xff]);
        } else {
            self.raw(&[0x85, 0xd2]);
        }
    }
}
