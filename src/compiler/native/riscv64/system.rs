//! Linux generic syscall ABI: a7 is the number, a0..a5 are arguments.
use super::*;
impl Rv<'_> {
    pub(super) fn syscall(&mut self, n: i64) {
        self.imm(A7, n);
        self.emit(0x73);
    }
    fn args(&mut self, first: u32, n: u32) {
        for reg in (first..first + n).rev() {
            self.pop(reg);
        }
    }
    pub(super) fn system(&mut self, s: Sys) {
        use Sys::*;
        match s {
            Argc => self.mov(A0, 19),
            Argv => self.mov(A0, 20),
            Env => self.mov(A0, 21),
            Thread => self.mov(A0, TOKEN),
            Parallel => self.imm(A0, 1),
            Scheduler => {
                self.pop(0);
                self.imm(A0, 0);
            }
            Context => {
                self.add(SP, SP, 80);
                self.imm(A0, -1);
            }
            Spawn => self.spawn(),
            ThreadExit => {
                self.imm(A0, 0);
                self.syscall(93);
            }
            Yield => self.syscall(124),
            WaitThread => {
                self.pop(A2);
                self.pop(A0);
                self.imm(A1, 0);
                self.imm(A3, 0);
                self.syscall(98);
            }
            Sleep | Unmap => {
                self.args(A0, 2);
                self.syscall(if s == Sleep { 101 } else { 215 });
            }
            Now | Resolution => {
                self.pop(A1);
                self.imm(A0, 0);
                self.syscall(if s == Now { 113 } else { 114 });
            }
            Time | Clock => {
                self.add(SP, SP, -16);
                self.imm(A0, if s == Time { 0 } else { 2 });
                self.mov(A1, SP);
                self.syscall(113);
                self.mem(true, K::L, A0, SP, 0);
                if s == Clock {
                    self.mem(true, K::L, A1, SP, 8);
                    self.imm(A2, 1000);
                    self.emit(r(0x02005033, A1, A1, A2));
                    self.imm(A2, 1_000_000);
                    self.emit(r(0x02000033, A0, A0, A2));
                    self.sum(A0, A0, A1);
                }
                self.add(SP, SP, 16);
            }
            Terminal => {
                self.pop(A2);
                self.pop(A0);
                self.imm(A1, 0x5401); // TCGETS
                self.syscall(29);
            }
            Read | Write | Seek => {
                self.args(A0, 3);
                self.syscall(match s {
                    Read => 63,
                    Write => 64,
                    _ => 62,
                });
            }
            Open => {
                self.args(A1, 3);
                self.imm(A0, -100);
                self.syscall(56);
            }
            Delete => {
                self.pop(A1);
                self.imm(A0, -100);
                self.imm(A2, 0);
                self.syscall(35);
            }
            Rename => {
                self.pop(A3);
                self.pop(A1);
                self.imm(A0, -100);
                self.imm(A2, -100);
                self.imm(A4, 0);
                self.syscall(276); // renameat2 with flags=0
            }
            Close | Exit => {
                self.pop(A0);
                self.syscall(if s == Close { 57 } else { 94 });
            }
            HeapExtent => {
                self.pop(0);
                self.imm(A0, 524288);
            }
            Heap => {
                self.0.needs_heap = true;
                self.address(A0, self.0.heap, false);
            }
            Map => {
                self.pop(A1);
                self.imm(A0, 0);
                self.imm(A2, 3);
                self.imm(A3, 34);
                self.imm(A4, -1);
                self.imm(A5, 0);
                self.syscall(222);
                self.emit(br(GE, A0, 0, 8));
                self.imm(A0, 0);
            }
            Save => {
                self.pop(A1);
                self.mem(false, K::UL, SP, A1, 0);
                self.mem(false, K::UL, FP, A1, 8);
                self.emit(0x17 | A2 << 7); // AUIPC a2,0
                self.add(A2, A2, 16);
                self.mem(false, K::UL, A2, A1, 16);
                self.imm(A0, 0);
            }
            Restore => {
                self.pop(A0);
                self.pop(A1);
                self.emit(br(NE, A0, 0, 8));
                self.imm(A0, 1);
                self.mem(true, K::UL, SP, A1, 0);
                self.mem(true, K::UL, FP, A1, 8);
                self.mem(true, K::UL, A2, A1, 16);
                self.emit(i(0x67, 0, A2, 0));
            }
            GetFp | SetFp => self.fenv(s == GetFp),
            Shell => self.shell(),
        }
    }
    fn fenv(&mut self, read: bool) {
        // fcsr[7:5] = RNE, RTZ, RDN, RUP. fenv_t stores the mode in
        // bits 14:13 in RNE, RDN, RUP, RTZ order.
        if read {
            self.emit(0x00302573); // frcsr a0
            self.imm(A1, 0x1f80);
        } else {
            self.pop(A0);
            self.imm(A1, 0);
        }
        for (mut src, mut dest) in [(4, 0), (3, 2), (2, 3), (1, 4), (0, 5)] {
            if !read {
                core::mem::swap(&mut src, &mut dest);
            }
            self.shr(A2, A0, src);
            self.emit(i(0x7013, A2, A2, 1));
            self.shl(A2, A2, dest);
            self.emit(r(0x6033, A1, A1, A2));
        }
        self.shr(A2, A0, if read { 5 } else { 13 });
        self.emit(i(0x7013, A2, A2, 3));
        self.shl(A2, A2, 1);
        self.imm(A3, if read { 0x9c } else { 0x78 });
        self.emit(r(0x5033, A3, A3, A2));
        self.emit(i(0x7013, A3, A3, 3));
        self.shl(A3, A3, if read { 13 } else { 5 });
        self.emit(r(0x6033, A0, A3, A1));
        if !read {
            self.emit(0x00351073);
            self.imm(A0, 0);
        }
    }
    fn spawn(&mut self) {
        // Place the argument on the child stack before clone. Both the
        // argument and the per-thread generation token use this value.
        self.pop(A2);
        self.pop(A1);
        self.pop(A5);
        self.pop(A6);
        self.add(A1, A1, -16);
        self.mem(false, K::UL, A5, A1, 0);
        self.mov(A4, A2);
        self.imm(A0, 0x350f00);
        self.imm(A3, 0);
        self.syscall(220);
        let parent = self.forward(NE, A0, 0);
        self.mem(true, K::UL, TOKEN, SP, 0);
        self.imm(ARGS, 1);
        self.emit(i(0x67, RA, A6, 0));
        self.imm(A0, 0);
        self.syscall(93);
        self.here(parent);
    }
    fn shell(&mut self) {
        self.pop(A6);
        let empty = self.forward(EQ, A6, 0);
        self.imm(A0, 17);
        for reg in A1..=A4 {
            self.imm(reg, 0);
        }
        self.syscall(220);
        let parent = self.forward(NE, A0, 0);
        self.add(SP, SP, -48);
        self.imm(A0, i64::from_le_bytes(*b"/bin/sh\0"));
        self.mem(false, K::UL, A0, SP, 32);
        self.imm(A1, 0x632d);
        self.mem(false, K::UL, A1, SP, 40);
        self.add(A0, SP, 32);
        self.add(A1, SP, 40);
        self.mem(false, K::UL, A0, SP, 0);
        self.mem(false, K::UL, A1, SP, 8);
        self.mem(false, K::UL, A6, SP, 16);
        self.mem(false, K::UL, 0, SP, 24);
        self.mov(A1, SP);
        self.mov(A2, 21);
        self.syscall(221);
        self.imm(A0, 127);
        self.syscall(93);
        self.here(parent);
        let error = self.forward(LT, A0, 0);
        self.add(SP, SP, -16);
        self.mov(A1, SP);
        self.imm(A2, 0);
        self.imm(A3, 0);
        self.syscall(260);
        self.emit(br(LT, A0, 0, 8));
        self.mem(true, K::I, A0, SP, 0);
        self.add(SP, SP, 16);
        self.emit(br(EQ, 0, 0, 8));
        self.here(empty);
        self.imm(A0, 1);
        self.here(error);
    }
}
