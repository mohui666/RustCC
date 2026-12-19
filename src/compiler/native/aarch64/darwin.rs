//! Calls into the macOS system interface. The compiler emits the Mach-O
//! bindings itself. The C library, including stdio and malloc, is shared
//! with the other RustCC targets.
use super::*;

impl Arm<'_> {
    pub(super) fn import(&mut self, name: &str) {
        self.e.imports.push((self.pos(), name.into()));
        // adrp/add x16, slot / ldr x16,[x16] / blr x16
        self.code(&[0x90000010, 0x91000210, 0xf9400210, 0xd63f0200]);
    }
    fn int_call(&mut self, name: &str) {
        self.import(name);
        self.normalize(K::I, 0);
    }
    pub(super) fn darwin(&mut self, s: Sys) {
        use Sys::*;
        match s {
            Argc => self.process_input(0, 0),
            Argv => self.process_input(0, 1),
            Env => self.process_input(0, 2),
            Thread => self.mov(0, 19),
            Parallel => self.imm(0, 2),
            Scheduler => {
                self.pop(31);
                self.imm(0, 0);
            }
            Context => {
                self.add(31, 31, 80);
                self.imm(0, -1);
            }
            Spawn => self.darwin_spawn(),
            ThreadExit => self.darwin_thread_exit(),
            Yield => self.int_call("sched_yield"),
            WaitThread => {
                self.add(31, 31, 32);
                self.int_call("sched_yield");
            }
            Sleep | Unmap => {
                self.args(0, 2);
                self.int_call(if s == Sleep { "nanosleep" } else { "munmap" });
                if s == Sleep {
                    let ok = self.hole(0xb4000000);
                    self.imm(0, -4);
                    self.here(ok);
                }
            }
            Now | Resolution => {
                self.pop(1);
                self.imm(0, 0);
                self.int_call(if s == Now {
                    "clock_gettime"
                } else {
                    "clock_getres"
                });
            }
            Time | Clock => {
                self.add(31, 31, -16);
                self.imm(0, if s == Time { 0 } else { 12 });
                self.mov(1, 31);
                self.import("clock_gettime");
                self.emit(0xa8c107e0);
                if s == Clock {
                    self.imm(2, 1000);
                    self.emit(0x9ac20821);
                    self.imm(2, 1_000_000);
                    self.emit(0x9b020400);
                }
            }
            Terminal => {
                self.args(0, 2);
                self.import("tcgetattr");
            }
            Read | Write | Seek => {
                self.args(0, 3);
                self.import(match s {
                    Read => "read",
                    Write => "write",
                    _ => "lseek",
                });
            }
            Open => {
                self.args(0, 3);
                // Translate the four internal flags to Darwin fcntl.h.
                self.code(&[
                    0x12000423, 0x53061824, 0x33170083, 0x53071c24, 0x33150083, 0x53092424,
                    0x33160083, 0x530a2824, 0x331d0083,
                ]);
                self.mov(1, 3);
                // Variadic mode_t lives on the stack in Apple's arm64 ABI.
                self.push(2);
                self.int_call("open");
                self.add(31, 31, 16);
            }
            Rename => {
                self.args(0, 2);
                self.int_call("rename");
            }
            Close | Exit | Delete => {
                self.pop(0);
                self.int_call(match s {
                    Close => "close",
                    Exit => "_exit",
                    _ => "unlink",
                });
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
                self.imm(3, 0x1002);
                self.imm(4, -1);
                self.imm(5, 0);
                self.import("mmap");
                self.code(&[0xf100001f, 0x9a9fa000]);
            }
            GetFp | SetFp | Save | Restore => self.control(s),
            Shell => self.darwin_shell(),
        }
    }
    fn darwin_thread_exit(&mut self) {
        self.imm(0, 0);
        self.import("pthread_exit");
        self.emit(0xd4200000);
    }
    fn darwin_spawn(&mut self) {
        self.pop(4);
        self.pop(3);
        self.pop(5);
        self.pop(6);
        for (i, r) in [5, 4, 20, 21, 22, 6].into_iter().enumerate() {
            self.mem(false, K::UL, r, 3, (8 * i) as i64);
        }
        self.emit(0x10000042); // adr x2, child
        let parent = self.hole(0x14000000);
        self.code(&[0xa9405c13, 0xa9415414, 0xa9424016]);
        self.push(19);
        self.imm(15, 1);
        self.emit(0xd63f0200);
        self.darwin_thread_exit();
        self.here(parent);
        self.add(31, 31, -16);
        self.mov(0, 31);
        self.imm(1, 0);
        self.int_call("pthread_create");
        self.pop(1);
        self.emit(0xcb0003e0); // neg x0,x0
        let error = self.hole(0xb5000000);
        self.mov(0, 1);
        self.int_call("pthread_detach");
        self.here(error);
    }
    fn darwin_shell(&mut self) {
        self.pop(0);
        let empty = self.hole(0xb4000000);
        self.push(0);
        self.int_call("fork");
        self.pop(6);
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
        self.import("execve");
        self.imm(0, 127);
        self.import("_exit");
        self.here(parent);
        self.emit(0xf100001f);
        let fail = self.hole(0x5400000b);
        self.add(31, 31, -16);
        self.mov(1, 31);
        self.imm(2, 0);
        self.int_call("waitpid");
        self.emit(0xf100001f);
        let failed = self.hole(0x5400000b);
        self.mem(true, K::I, 0, 31, 0);
        self.here(failed);
        self.add(31, 31, 16);
        let done = self.hole(0x14000000);
        self.here(empty);
        self.imm(0, 1);
        self.here(done);
        self.here(fail);
    }
}
