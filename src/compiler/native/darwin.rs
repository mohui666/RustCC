//! Darwin's x86-64 system ABI. The private C calling convention keeps its
//! arguments on the stack. Move them into the System V integer registers
//! and align the stack at each libSystem boundary.
use super::*;
impl Encoder {
    pub(super) fn mac_call(&mut self, name: &str) {
        // Use a temporary frame to restore RSP after aligning it. There
        // are no vector arguments, including in the variadic open call.
        self.raw(&[
            0x55, 0x48, 0x89, 0xe5, 0x48, 0x83, 0xe4, 0xf0, 0x31, 0xc0, 0xff, 0x15,
        ]);
        let at = self.hole();
        self.imports.push((at, name.into()));
        self.raw(&[0xc9]);
    }
    fn mac_int(&mut self, name: &str) {
        self.mac_call(name);
        self.raw(&[0x48, 0x98]);
    }
    pub(super) fn darwin_trap(&mut self, s: Sys) -> bool {
        use Sys::*;
        match s {
            Argc | Argv | Env | Thread | GetFp | SetFp | Save | Restore | Heap | HeapExtent => {
                return false;
            }
            Parallel => self.raw(&[0xb8, 2, 0, 0, 0]),
            Scheduler | Context => {
                self.pop_args(if s == Scheduler { 1 } else { 5 });
                self.raw(&[0x31, 0xc0]);
            }
            Spawn => self.mac_spawn(),
            ThreadExit => self.mac_thread_exit(),
            Yield | WaitThread => {
                if s == WaitThread {
                    self.pop_args(2);
                }
                self.mac_int("sched_yield");
            }
            Now | Resolution => {
                self.raw(&[0x5e, 0x31, 0xff]);
                self.mac_int(if s == Now {
                    "clock_gettime"
                } else {
                    "clock_getres"
                });
            }
            Time | Clock => {
                self.raw(&[0x48, 0x83, 0xec, 16, 0x48, 0x89, 0xe6, 0xbf]);
                self.int(if s == Time { 0 } else { 12 });
                self.mac_call("clock_gettime");
                if s == Clock {
                    // Convert the timespec to clock ticks (microseconds).
                    self.raw(&[
                        0x59, 0x58, 0x48, 0x69, 0xc9, 0x40, 0x42, 0x0f, 0, 0x31, 0xd2, 0xbf, 0xe8,
                        3, 0, 0, 0x48, 0xf7, 0xf7, 0x48, 1, 0xc8,
                    ]);
                } else {
                    self.raw(&[0x58, 0x59]);
                }
            }
            Terminal => {
                self.raw(&[0x5e, 0x5f]);
                self.mac_int("tcgetattr");
            }
            Read | Write | Seek => {
                self.raw(&[0x5a, 0x5e, 0x5f]);
                self.mac_call(match s {
                    Read => "read",
                    Write => "write",
                    _ => "lseek",
                });
            }
            Open => {
                self.raw(&[0x5a, 0x5e, 0x5f, 0x89, 0xf0, 0x83, 0xe6, 3]);
                // Translate create, exclusive, truncate and append.
                for (internal, darwin) in [(64, 0x200), (128, 0x800), (512, 0x400), (1024, 8)] {
                    self.raw(&[0xa9]);
                    self.int(internal);
                    self.raw(&[0x74, 6, 0x81, 0xce]);
                    self.int(darwin);
                }
                self.mac_int("open");
            }
            Rename | Unmap | Sleep => {
                self.raw(&[0x5e, 0x5f]);
                self.mac_int(match s {
                    Rename => "rename",
                    Unmap => "munmap",
                    _ => "nanosleep",
                });
                if s == Sleep {
                    self.raw(&[
                        0x48, 0x85, 0xc0, 0x74, 7, 0x48, 0xc7, 0xc0, 0xfc, 0xff, 0xff, 0xff,
                    ]);
                }
            }
            Close | Delete | Exit => {
                self.raw(&[0x5f]);
                self.mac_int(match s {
                    Close => "close",
                    Delete => "unlink",
                    _ => "_exit",
                });
            }
            Map => {
                self.raw(&[
                    0x5e, 0x31, 0xff, 0xba, 3, 0, 0, 0, 0xb9, 2, 16, 0, 0, 0x49, 0xc7, 0xc0, 0xff,
                    0xff, 0xff, 0xff, 0x45, 0x31, 0xc9,
                ]);
                self.mac_call("mmap");
                self.raw(&[0x48, 0x85, 0xc0, 0x79, 2, 0x31, 0xc0]);
            }
            Shell => self.mac_shell(),
        }
        true
    }
    fn mac_thread_exit(&mut self) {
        self.raw(&[0x31, 0xff]);
        self.mac_call("pthread_exit");
        self.raw(&[0x0f, 0x0b]);
    }
    fn mac_spawn(&mut self) {
        // Save the token, process registers, and start function in the
        // new worker's context. The child receives that pointer in RDI.
        self.raw(&[
            0x58, 0x59, 0x5a, 0x5f, 0x48, 0x89, 0x11, 0x4c, 0x89, 0x61, 8, 0x4c, 0x89, 0x69, 16,
            0x4c, 0x89, 0x71, 24, 0x48, 0x89, 0x79, 32, 0x48, 0x83, 0xec, 16, 0x48, 0x89, 0xe7,
            0x31, 0xf6, 0x48, 0x8d, 0x15, 5, 0, 0, 0, 0xe9,
        ]);
        let parent = self.hole();
        self.cpu_features();
        self.raw(&[
            0x48, 0x8b, 0x1f, 0x4c, 0x8b, 0x67, 8, 0x4c, 0x8b, 0x6f, 16, 0x4c, 0x8b, 0x77, 24,
            0x53, 0x41, 0xba, 1, 0, 0, 0, 0xff, 0x57, 32,
        ]);
        self.mac_thread_exit();
        self.here(parent);
        self.mac_int("pthread_create");
        self.raw(&[0x5f, 0x59, 0x48, 0xf7, 0xd8, 0x0f, 0x85]);
        let error = self.hole();
        self.mac_int("pthread_detach");
        self.here(error);
    }
    fn mac_shell(&mut self) {
        self.raw(&[0x5f, 0x48, 0x85, 0xff, 0x0f, 0x84]);
        let empty = self.hole();
        self.raw(&[0x57]);
        self.mac_int("fork");
        self.raw(&[0x59, 0x48, 0x85, 0xc0, 0x0f, 0x85]);
        let parent = self.hole();
        // Construct /bin/sh -c COMMAND with a null-terminated argv.
        self.raw(&[0x48, 0xb8]);
        self.raw(b"/bin/sh\0");
        self.raw(&[
            0x50, 0x48, 0x89, 0xe7, 0x68, 45, 99, 0, 0, 0x48, 0x89, 0xe6, 0x6a, 0, 0x51, 0x56,
            0x57, 0x48, 0x89, 0xe6,
        ]);
        self.process_input(2, 2);
        self.mac_call("execve");
        self.raw(&[0xbf, 127, 0, 0, 0]);
        self.mac_call("_exit");
        self.here(parent);
        self.raw(&[0x48, 0x85, 0xc0, 0x0f, 0x88]);
        let fail = self.hole();
        self.raw(&[0x89, 0xc7, 0x6a, 0, 0x48, 0x89, 0xe6, 0x31, 0xd2]);
        self.mac_int("waitpid");
        self.raw(&[0x59, 0x48, 0x85, 0xc0, 0x48, 0x0f, 0x49, 0xc1, 0xe9]);
        let done = self.hole();
        self.here(empty);
        self.raw(&[0xb8, 1, 0, 0, 0]);
        self.here(fail);
        self.here(done);
    }
}
