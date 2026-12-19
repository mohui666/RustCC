use super::*;

impl Arm<'_> {
    pub(super) fn syscall(&mut self, n: i64) {
        self.imm(8, n);
        self.emit(0xd4000001);
    }
    pub(super) fn args(&mut self, first: u32, n: u32) {
        for r in (first..first + n).rev() {
            self.pop(r);
        }
    }
    pub(super) fn trap(&mut self, s: Sys) {
        #[cfg(not(target_os = "none"))]
        if self.e.target.is_windows() && self.windows_trap(s) {
            return;
        }
        if self.e.target.is_macos() {
            return self.darwin(s);
        }
        use Sys::*;
        match s {
            Argc => self.process_input(0, 0),
            Argv => self.process_input(0, 1),
            Env => self.process_input(0, 2),
            Thread => self.mov(0, 19),
            Parallel => self.imm(0, 1),
            Scheduler => {
                self.pop(31);
                self.imm(0, 0);
            }
            Context => {
                self.add(31, 31, 80);
                self.imm(0, -1);
            }
            Spawn => self.spawn(),
            ThreadExit => {
                self.imm(0, 0);
                self.syscall(93);
            }
            Yield => self.syscall(124),
            WaitThread => {
                self.pop(2);
                self.pop(0);
                self.imm(1, 0);
                self.imm(3, 0);
                self.syscall(98);
            }
            Sleep | Unmap => {
                self.args(0, 2);
                self.syscall(if s == Sleep { 101 } else { 215 });
            }
            Now | Resolution => {
                self.pop(1);
                self.imm(0, 0);
                self.syscall(if s == Now { 113 } else { 114 });
            }
            Time | Clock => {
                self.add(31, 31, -16);
                self.imm(0, if s == Time { 0 } else { 2 });
                self.mov(1, 31);
                self.syscall(113);
                self.emit(0xa8c107e0);
                if s == Clock {
                    self.imm(2, 1000);
                    self.emit(0x9ac20821);
                    self.imm(2, 1_000_000);
                    self.emit(0x9b020400);
                }
            }
            Terminal => {
                self.pop(2);
                self.pop(0);
                self.imm(1, 0x5401); // TCGETS
                self.syscall(29);
            }
            Read | Write | Seek => {
                self.args(0, 3);
                self.syscall(match s {
                    Read => 63,
                    Write => 64,
                    _ => 62,
                });
            }
            Open => {
                self.args(1, 3);
                self.imm(0, -100);
                self.syscall(56);
            }
            Delete => {
                self.pop(1);
                self.imm(0, -100);
                self.imm(2, 0);
                self.syscall(35);
            }
            Rename => {
                self.pop(3);
                self.pop(1);
                self.imm(0, -100);
                self.imm(2, -100);
                self.syscall(38);
            }
            Close | Exit => {
                self.pop(0);
                self.syscall(if s == Close { 57 } else { 94 });
            }
            HeapExtent => {
                self.pop(0);
                self.imm(0, 524288);
            }
            Heap => {
                self.e.needs_heap = true;
                self.address(0, self.e.heap, false);
            }
            Map => {
                self.pop(1);
                self.imm(0, 0);
                self.imm(2, 3);
                self.imm(3, 34);
                self.imm(4, -1);
                self.imm(5, 0);
                self.syscall(222);
                self.code(&[0xf100001f, 0x9a9fa000]);
            }
            GetFp | SetFp | Save | Restore => self.control(s),
            Shell => self.shell(),
        }
    }
    // Map between the library fenv_t encoding and FPCR/FPSR. The two
    // directed rounding modes have the opposite order on AArch64.
    pub(super) fn control(&mut self, s: Sys) {
        match s {
            Sys::GetFp => self.code(&[
                0xd53b4401, 0xd53b4422, 0xd283f000, 0xb3400040, 0xd3411042, 0xb37e0c40, 0xd3565822,
                0xb3720040, 0xd3575c22, 0xb3730040,
            ]),
            Sys::SetFp => {
                self.pop(0);
                self.code(&[
                    0xd34e3801, 0xd36aa421, 0xd34d3402, 0xb3690041, 0xd51b4401, 0xd3421401,
                    0x92400002, 0xb37f0c22, 0xd51b4422,
                ]);
                self.imm(0, 0);
            }
            Sys::Save => {
                self.pop(1);
                self.mov(2, 31);
                self.mem(false, K::UL, 2, 1, 0);
                self.mem(false, K::UL, 29, 1, 8);
                for i in 0..locals::COUNT as u32 {
                    self.mem(false, K::UL, locals::FIRST + i, 1, 24 + i64::from(i) * 8);
                }
                self.emit(0x10000062); // adr x2, .+12
                self.mem(false, K::UL, 2, 1, 16);
                self.imm(0, 0);
            }
            Sys::Restore => {
                self.pop(0);
                self.pop(1);
                self.code(&[0xf100001f, 0x9a801400]);
                self.mem(true, K::UL, 2, 1, 0);
                self.mov(31, 2);
                self.mem(true, K::UL, 29, 1, 8);
                self.mem(true, K::UL, 2, 1, 16);
                for i in 0..locals::COUNT as u32 {
                    self.mem(true, K::UL, locals::FIRST + i, 1, 24 + i64::from(i) * 8);
                }
                self.emit(0xd61f0040);
            }
            _ => unreachable!(),
        }
    }
    fn spawn(&mut self) {
        // clone(flags, stack, parent_tid, tls, child_tid) on AArch64.
        self.pop(2);
        self.pop(1);
        self.pop(5);
        self.pop(6);
        self.add(1, 1, -16);
        self.mem(false, K::UL, 5, 1, 0);
        self.mov(4, 2);
        self.imm(0, 0x350f00);
        self.imm(3, 0);
        self.syscall(220);
        let parent = self.hole(0xb5000000);
        self.mem(true, K::UL, 19, 31, 0);
        self.imm(15, 1);
        self.emit(0xd63f00c0);
        self.imm(0, 0);
        self.syscall(93);
        self.here(parent);
    }
    fn shell(&mut self) {
        self.pop(6);
        let empty = self.hole(0xb4000006);
        self.imm(0, 17);
        for i in 1..=4 {
            self.imm(i, 0);
        }
        self.syscall(220);
        let parent = self.hole(0xb5000000);
        self.add(31, 31, -48);
        self.imm(0, i64::from_le_bytes(*b"/bin/sh\0"));
        self.mem(false, K::UL, 0, 31, 32);
        self.imm(1, 0x632d);
        self.mem(false, K::UL, 1, 31, 40);
        self.add(0, 31, 32);
        self.add(1, 31, 40);
        self.mem(false, K::UL, 0, 31, 0);
        self.mem(false, K::UL, 1, 31, 8);
        self.mem(false, K::UL, 6, 31, 16);
        self.mem(false, K::UL, 31, 31, 24);
        self.mov(1, 31);
        self.process_input(2, 2);
        self.syscall(221);
        self.imm(0, 127);
        self.syscall(93);
        self.here(parent);
        self.emit(0xf100001f);
        let error = self.hole(0x5400000b);
        self.add(31, 31, -16);
        self.mov(1, 31);
        self.imm(2, 0);
        self.imm(3, 0);
        self.syscall(260);
        self.emit(0xf100001f);
        let failed = self.hole(0x5400000b);
        self.mem(true, K::I, 0, 31, 0);
        self.here(failed);
        self.add(31, 31, 16);
        let done = self.hole(0x14000000);
        self.here(empty);
        self.imm(0, 1);
        self.here(done);
        self.here(error);
    }
}
