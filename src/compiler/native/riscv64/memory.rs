//! Scalar and aligned bulk transfers, dynamic storage and atomic operations.
use super::*;
impl Rv<'_> {
    // a0 is preserved as the result. a1 is the source (or fill byte),
    // a2 is the remaining count, a3 the destination cursor.
    pub(super) fn transfer(&mut self, fill: bool, overlap: bool) {
        let empty = self.forward(EQ, A2, 0);
        self.mov(A3, A0);
        let backward = if overlap && !fill {
            self.diff(A4, A0, A1);
            let forward = self.forward(GEU, A4, A2);
            self.sum(A1, A1, A2);
            self.sum(A3, A3, A2);
            self.copy_run(false, true);
            let done = self.forward(EQ, 0, 0);
            self.here(forward);
            Some(done)
        } else {
            None
        };
        self.copy_run(fill, false);
        if let Some(at) = backward {
            self.here(at);
        }
        self.here(empty);
    }

    fn byte_ones(&mut self, ones: u32, tmp: u32) {
        self.imm(ones, 0x0101);
        for shift in [16, 32] {
            self.shl(tmp, ones, shift);
            self.emit(r(0x6033, ones, ones, tmp));
        }
    }
    fn copy_run(&mut self, fill: bool, back: bool) {
        self.imm(A5, 8);
        let small = self.forward(LTU, A2, A5);
        let skew = if fill {
            None
        } else {
            self.emit(r(0x4033, A4, A3, A1));
            self.emit(i(0x7013, A4, A4, 7));
            Some(self.forward(NE, A4, 0))
        };
        // Align both pointers together, from the end for a descending move.
        let prefix = self.pos();
        self.emit(i(0x7013, A4, A3, 7));
        let aligned = self.forward(EQ, A4, 0);
        self.copy_chunk(fill, back, K::U8, 1);
        self.back(EQ, 0, 0, prefix);
        self.here(aligned);
        let tail = self.forward(LTU, A2, A5);
        if fill {
            self.emit(i(0x7013, A1, A1, 255));
            self.byte_ones(A4, A6);
            self.emit(r(0x02000033, A1, A1, A4));
        }
        self.imm(A6, 64);
        let short = self.forward(LTU, A2, A6);
        let long_loop = self.pos();
        self.copy_chunk(fill, back, K::UL, 8);
        self.back(GEU, A2, A6, long_loop);
        self.here(short);
        let last = self.forward(LTU, A2, A5);
        let words = self.pos();
        self.copy_chunk(fill, back, K::UL, 1);
        self.back(GEU, A2, A5, words);
        if let Some(at) = skew {
            let done = self.forward(EQ, 0, 0);
            self.here(at);
            let bytes = self.pos();
            self.copy_chunk(fill, back, K::U8, 8);
            self.back(GEU, A2, A5, bytes);
            self.here(done);
        }
        self.here(last);
        let full = self.forward(EQ, A2, 0);
        self.here(small);
        self.here(tail);
        let bytes = self.pos();
        self.copy_chunk(fill, back, K::U8, 1);
        self.back(NE, A2, 0, bytes);
        self.here(full);
    }

    // Visit chunks in memmove order even when the source and destination
    // differ by a single byte. a0 is never changed.
    fn copy_chunk(&mut self, fill: bool, back: bool, k: K, n: i64) {
        let size = k.size() as i64;
        for j in 0..n {
            let offset = if back { -(j + 1) * size } else { j * size };
            if !fill {
                self.mem(true, k, A4, A1, offset);
            }
            self.mem(false, k, if fill { A1 } else { A4 }, A3, offset);
        }
        let stride = if back { -n * size } else { n * size };
        if !fill {
            self.add(A1, A1, stride);
        }
        self.add(A3, A3, stride);
        self.add(A2, A2, -n * size);
    }
    pub(super) fn memory(&mut self, b: Bytes) {
        if matches!(b, Bytes::Fill | Bytes::Copy | Bytes::Move) {
            self.transfer(b == Bytes::Fill, b == Bytes::Move);
            return;
        }
        // A3 is the scan cursor. Bounded scans start at zero for a miss.
        // strlen keeps the base in A0 to subtract after finding the NUL.
        let bounded = b != Bytes::Length;
        self.mov(A3, A0);
        if bounded {
            self.imm(A0, 0);
        }
        if b == Bytes::Find {
            self.emit(i(0x7013, A1, A1, 255)); // andi
        }
        let small = bounded.then(|| {
            self.imm(5, 8);
            self.forward(LTU, A2, 5)
        });
        // Never issue an unaligned LD. A single prefix aligns both inputs
        // of memcmp only when they have the same residue modulo eight.
        let skew = (b == Bytes::Compare).then(|| {
            self.emit(r(0x4033, A4, A1, A3));
            self.emit(i(0x7013, A4, A4, 7));
            self.forward(NE, A4, 0)
        });
        let prefix = self.pos();
        self.emit(i(0x7013, A4, A3, 7));
        let aligned = self.forward(EQ, A4, 0);
        let head_hit = self.scan_byte(b);
        self.back(EQ, 0, 0, prefix);
        self.here(aligned);
        // The prefix reads at most seven bytes when at least eight were
        // available. A final partial word must still use byte reads.
        let tail = bounded.then(|| self.forward(LTU, A2, 5));
        if b != Bytes::Compare {
            self.byte_ones(A6, A7);
            self.shl(A7, A6, 7);
            if b == Bytes::Find {
                self.emit(r(0x02000033, 6, A1, A6)); // replicate needle
            }
        }
        let block = self.pos();
        self.mem(true, K::UL, A4, A3, 0);
        let candidate = if b == Bytes::Compare {
            self.mem(true, K::UL, A5, A1, 0);
            let mismatch = self.forward(NE, A4, A5);
            self.add(A1, A1, 8);
            mismatch
        } else {
            if b == Bytes::Find {
                self.emit(r(0x4033, A4, A4, 6));
            }
            // A nonzero (word - ones) & ~word & high_bits indicates
            // at least one zero byte. Locate the first one in order.
            self.diff(A5, A4, A6);
            self.emit(i(0x4013, A4, A4, -1));
            self.emit(r(0x7033, A5, A5, A4));
            self.emit(r(0x7033, A5, A5, A7));
            self.forward(NE, A5, 0)
        };
        self.add(A3, A3, 8);
        if bounded {
            self.add(A2, A2, -8);
            self.back(GEU, A2, 5, block);
        } else {
            self.back(EQ, 0, 0, block);
        }
        let mut differences = [0; 8];
        if let Some(at) = skew {
            let finished = self.forward(EQ, 0, 0);
            self.here(at);
            let group = self.pos();
            for (offset, branch) in differences.iter_mut().enumerate() {
                self.mem(true, K::U8, A4, A3, offset as i64);
                self.mem(true, K::U8, A5, A1, offset as i64);
                self.diff(A0, A4, A5);
                *branch = self.forward(NE, A0, 0);
            }
            self.add(A1, A1, 8);
            self.add(A3, A3, 8);
            self.add(A2, A2, -8);
            self.back(GEU, A2, 5, group);
            self.here(finished);
        }
        for jump in [small, tail].into_iter().flatten() {
            self.here(jump);
        }
        let empty = bounded.then(|| self.forward(EQ, A2, 0));
        self.here(candidate);
        let last = self.pos();
        let done = self.scan_byte(b);
        if bounded {
            self.back(NE, A2, 0, last);
        } else {
            self.back(EQ, 0, 0, last);
        }
        if skew.is_some() {
            for mismatch in differences {
                self.here(mismatch);
            }
        }
        self.here(head_hit);
        self.here(done);
        if let Some(at) = empty {
            self.here(at);
        }
        if !bounded {
            self.diff(A0, A3, A0);
        }
    }
    // Branch to the common exit on a match (or the first difference).
    fn scan_byte(&mut self, b: Bytes) -> usize {
        self.mem(true, K::U8, A4, A3, 0);
        let hit = match b {
            Bytes::Length => self.forward(EQ, A4, 0),
            Bytes::Find => {
                self.emit(br(NE, A4, A1, 12));
                self.mov(A0, A3);
                self.forward(EQ, 0, 0)
            }
            _ => {
                self.mem(true, K::U8, A5, A1, 0);
                self.diff(A0, A4, A5);
                self.add(A1, A1, 1);
                self.forward(NE, A0, 0)
            }
        };
        self.add(A3, A3, 1);
        if b != Bytes::Length {
            self.add(A2, A2, -1);
        }
        hit
    }
    pub(super) fn dynamic(&mut self, op: Op, slot: usize) {
        let at = -(slot as i64);
        if matches!(op, StackAlloc(_)) {
            self.pop(A0);
            self.mem(false, K::UL, A0, FP, at + 8);
            self.add(A1, A0, 15);
            self.emit(i(0x7013, A1, A1, -16));
            self.diff(SP, SP, A1);
            self.mem(false, K::UL, SP, FP, at);
        } else {
            self.mem(true, K::UL, A0, FP, at);
            self.mem(true, K::UL, A2, FP, at + 8);
            if matches!(op, StackFree(_)) {
                self.add(A1, A2, 15);
                self.emit(i(0x7013, A1, A1, -16));
                self.sum(SP, A0, A1);
            } else {
                self.imm(A1, 0);
                self.transfer(true, false);
            }
        }
    }
    pub(super) fn thread_local(&mut self) {
        self.pop(A0);
        self.imm(A1, 16);
        let main = self.forward(EQ, TOKEN, A1);
        self.mem(true, K::UL, A1, TOKEN, 0);
        self.mem(true, K::UL, A0, A0, -8);
        self.sum(A0, A0, A1);
        self.here(main);
        self.push(A0);
    }
    pub(super) fn atomic_op(&mut self, a: A) {
        let k = match a {
            A::CompilerFence => return,
            A::Fence => {
                self.emit(0x0330000f);
                return;
            }
            A::Lock | A::Unlock => {
                self.address(A0, 0, false);
                if a == A::Lock {
                    self.imm(A1, 1);
                    let retry = self.pos();
                    self.emit(r(0x0e00202f, A2, A0, A1)); // amoswap.w.aqrl
                    self.back(NE, A2, 0, retry);
                } else {
                    self.emit(r(0x0a00202f, 0, A0, 0)); // amoswap.w.rl
                }
                return;
            }
            A::Load(k) => {
                self.pop(A0);
                self.emit(0x0330000f);
                self.mem(true, k, A0, A0, 0);
                self.emit(0x0230000f);
                self.push(A0);
                return;
            }
            A::Compare(k) => {
                self.pop(A2);
                self.pop(A1);
                self.pop(A0);
                self.mem(true, k, A7, A1, 0);
                k
            }
            A::Store(k) | A::Exchange(k) | A::FetchAdd(k, _) => {
                self.pop(A2);
                self.pop(A0);
                k
            }
        };
        let width = if k.size() == 8 { 0x3000 } else { 0x2000 };
        let add = matches!(a, A::FetchAdd(..));
        let compare = matches!(a, A::Compare(_));
        let old = matches!(a, A::Exchange(_) | A::FetchAdd(_, true));
        if k.size() >= 4 && !compare {
            let op = if add { 0x0600002f } else { 0x0e00002f };
            self.emit(r(op | width, 5, A0, A2));
            if add && !old {
                self.sum(A2, A2, 5);
            }
            let result = if old { 5 } else { A2 };
            self.normalize(k, result);
            self.push(result);
            return;
        }
        // Byte/halfword updates mask a naturally aligned reservation word.
        // Keep the LR/SC sequence within the constrained 16 instructions.
        let narrow = k.size() < 4;
        if narrow {
            self.emit(i(0x7013, A3, A0, -4));
            self.emit(i(0x7013, A4, A0, 3));
            self.shl(A4, A4, 3);
            self.imm(A5, if k.size() == 1 { 255 } else { 65535 });
            self.emit(r(0x1033, A5, A5, A4));
            self.emit(i(0x4013, A6, A5, -1));
        } else {
            self.mov(A3, A0);
        }
        let retry = self.pos();
        self.emit(r(0x1600002f | width, 6, A3, 0)); // lr.aqrl
        if narrow {
            self.emit(r(0x5033, 5, 6, A4));
        } else {
            self.mov(5, 6);
        }
        self.normalize(k, 5);
        let failed = compare.then(|| self.forward(NE, 5, A7));
        if add {
            self.sum(22, A2, 5);
        } else {
            self.mov(22, A2);
        }
        let src = if narrow {
            self.emit(r(0x1033, 7, 22, A4));
            self.emit(r(0x7033, 7, 7, A5));
            self.emit(r(0x7033, 6, 6, A6));
            self.emit(r(0x6033, 7, 7, 6));
            7
        } else {
            22
        };
        self.emit(r(0x1a00002f | width, 23, A3, src)); // sc.rl
        self.back(NE, 23, 0, retry);
        if let Some(failed) = failed {
            self.imm(A0, 1);
            let done = self.forward(EQ, 0, 0);
            self.here(failed);
            self.mem(false, k, 5, A1, 0);
            self.imm(A0, 0);
            self.here(done);
            self.push(A0);
        } else {
            if !old {
                self.normalize(k, 22);
            }
            self.push(if old { 5 } else { 22 });
        }
    }
}
