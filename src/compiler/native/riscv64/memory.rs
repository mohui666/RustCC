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
            let start = self.pos();
            self.mem(true, K::U8, A4, A1, -1);
            self.mem(false, K::U8, A4, A3, -1);
            self.add(A1, A1, -1);
            self.add(A3, A3, -1);
            self.add(A2, A2, -1);
            self.back(NE, A2, 0, start);
            let done = self.forward(EQ, 0, 0);
            self.here(forward);
            Some(done)
        } else {
            None
        };
        if fill {
            self.emit(i(0x7013, A1, A1, 255));
            self.imm(A4, 0x0101010101010101);
            self.emit(r(0x02000033, A1, A1, A4));
            self.mov(A4, A0);
        } else {
            self.emit(r(0x6033, A4, A0, A1));
        }
        self.emit(i(0x7013, A4, A4, 7));
        let bytes = self.forward(NE, A4, 0);
        for count in [64, 8] {
            self.imm(A5, count);
            let tail = self.forward(LTU, A2, A5);
            let start = self.pos();
            for j in 0..count / 8 {
                if !fill {
                    self.mem(true, K::UL, A4, A1, j * 8);
                }
                self.mem(false, K::UL, if fill { A1 } else { A4 }, A3, j * 8);
            }
            if !fill {
                self.add(A1, A1, count);
            }
            self.add(A3, A3, count);
            self.add(A2, A2, -count);
            self.back(GEU, A2, A5, start);
            self.here(tail);
        }
        let aligned = self.forward(EQ, A2, 0);
        self.here(bytes);
        let start = self.pos();
        if !fill {
            self.mem(true, K::U8, A4, A1, 0);
            self.add(A1, A1, 1);
        }
        self.mem(false, K::U8, if fill { A1 } else { A4 }, A3, 0);
        self.add(A3, A3, 1);
        self.add(A2, A2, -1);
        self.back(NE, A2, 0, start);
        self.here(aligned);
        if let Some(back) = backward {
            self.here(back);
        }
        self.here(empty);
    }
    pub(super) fn memory(&mut self, b: Bytes) {
        if b == Bytes::Length {
            self.pop(A0);
            self.mov(A3, A0);
            let start = self.pos();
            self.mem(true, K::U8, A4, A3, 0);
            self.add(A3, A3, 1);
            self.back(NE, A4, 0, start);
            self.diff(A0, A3, A0);
            self.add(A0, A0, -1);
        } else {
            self.pop(A2);
            self.pop(A1);
            self.pop(A0);
            if matches!(b, Bytes::Compare | Bytes::Find) {
                let find = b == Bytes::Find;
                self.mov(A3, A0);
                self.imm(A0, 0);
                if find {
                    self.emit(i(0x7013, A1, A1, 255));
                }
                let empty = self.forward(EQ, A2, 0);
                let start = self.pos();
                self.mem(true, K::U8, A4, A3, 0);
                let done = if find {
                    self.emit(br(NE, A4, A1, 12));
                    self.mov(A0, A3);
                    self.forward(EQ, 0, 0)
                } else {
                    self.mem(true, K::U8, A5, A1, 0);
                    self.add(A1, A1, 1);
                    self.diff(A0, A4, A5);
                    self.forward(NE, A0, 0)
                };
                self.add(A3, A3, 1);
                self.add(A2, A2, -1);
                self.back(NE, A2, 0, start);
                self.here(done);
                self.here(empty);
            } else {
                self.transfer(b == Bytes::Fill, b == Bytes::Move);
            }
        }
        self.push(A0);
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
    pub(super) fn thread_local(&mut self, n: usize) {
        self.pop(A1);
        self.emit(i(0x7013, A2, TOKEN, 15));
        self.add(A2, A2, 1);
        self.imm(A3, n as i64 + 8);
        self.emit(r(0x02000033, A2, A2, A3));
        self.sum(A0, A1, A2);
        self.mem(true, K::UL, A4, A0, -8);
        let ready = self.forward(EQ, A4, TOKEN);
        self.mem(false, K::UL, TOKEN, A0, -8);
        self.imm(A2, n as i64);
        self.transfer(false, false);
        self.here(ready);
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
