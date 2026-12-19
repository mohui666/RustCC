//! Thread support in the private stack ABI. Workers use RBX for the
//! address of their thread descriptor. The main thread keeps the value 16.
use super::*;

impl Encoder {
    pub(super) fn thread_local(&mut self) {
        // Worker address = task->tls + header->offset.
        self.raw(&[
            0x58, 0x48, 0x83, 0xfb, 16, 0x74, 7, 0x48, 0x8b, 0x40, 0xf8, 0x48, 0x03, 0x03, 0x50,
        ]);
    }
    // The first reserved word holds the record lock, a loop counter and
    // the guest's 32-bit code address for thrd_yield. Relocatable objects
    // share this word even if thrd_create is in another translation unit.
    pub(super) fn schedule_point(&mut self) {
        self.global(0);
        self.raw(&[
            0xfe, 0x40, 1, 0x75, 9, 0x8b, 0x40, 4, 0x85, 0xc0, 0x74, 2, 0xff, 0xd0,
        ]);
    }
    pub(super) fn thread_op(&mut self, sys: Sys) {
        use Sys::*;
        let linux = self.target.is_linux();
        match sys {
            Parallel => self.raw(&[0xb8, u8::from(linux), 0, 0, 0]),
            Scheduler => {
                self.global(0);
                self.raw(&[0x59, 0x89, 0x48, 4, 0x31, 0xc0]);
            }
            Thread => self.raw(&[0x48, 0x89, 0xd8]),
            Now | Resolution if linux => {
                self.raw(&[0x5e, 0x31, 0xff]);
                self.syscall(if sys == Now { 228 } else { 229 }, 0);
            }
            Resolution => {
                // The system clock is sampled at 100 Hz.
                self.raw(&[0x5f, 0x31, 0xc0, 0x48, 0x89, 7, 0x48, 0xc7, 0x47, 8]);
                self.int(10_000_000);
            }
            Now => {
                // RustLinux gettimeofday writes two 32-bit fields.
                self.raw(&[0x5f, 0x57, 0x31, 0xf6]);
                self.syscall(0, 78);
                self.raw(&[
                    0x5f, 0x48, 0x63, 0x0f, 0x69, 0x57, 4, 0xe8, 3, 0, 0, 0x48, 0x89, 0x0f, 0x48,
                    0x89, 0x57, 8,
                ]);
            }
            Spawn if linux => self.clone_thread(),
            ThreadExit if linux => {
                self.raw(&[0x31, 0xff]);
                self.syscall(60, 1);
            }
            Yield if linux => self.syscall(24, 0),
            WaitThread if linux => {
                // FUTEX_WAIT on the word cleared by CLONE_CHILD_CLEARTID.
                self.raw(&[0x5a, 0x5f, 0x31, 0xf6, 0x45, 0x31, 0xd2]);
                self.syscall(202, 0);
            }
            Sleep if linux => {
                self.raw(&[0x5e, 0x5f]);
                self.syscall(35, 0);
            }
            Sleep => {
                // RustLinux sleeps in 100 Hz ticks. Round nanoseconds up
                // and allow a tick for the partially elapsed interval.
                self.raw(&[0x5e, 0x5e, 0x8b, 0x46, 8, 0x05]);
                self.int(9_999_999);
                self.raw(&[0x31, 0xd2, 0xb9]);
                self.int(10_000_000);
                self.raw(&[0xf7, 0xf1, 0x48, 0x6b, 0x3e, 100, 0x0f, 0x80]);
                let overflow = self.hole();
                self.raw(&[0x48, 0x8d, 0x7c, 0x07, 1]);
                self.syscall(0, 103);
                self.raw(&[0xe9]);
                let done = self.hole();
                self.here(overflow);
                self.raw(&[0x6a, 0xea, 0x58]); // -EINVAL
                self.here(done);
            }
            Context if !linux => self.switch_thread(),
            // The runtime selects the available path with __rcc_parallel.
            Context | Spawn | WaitThread | Yield | ThreadExit => {
                let bytes = match sys {
                    Context => 40,
                    Spawn => 32,
                    WaitThread => 16,
                    _ => 0,
                };
                if bytes != 0 {
                    self.raw(&[0x48, 0x83, 0xc4, bytes]);
                }
                self.raw(&[0x6a, 0xff, 0x58]);
            }
            _ => unreachable!(),
        }
    }
    fn clone_thread(&mut self) {
        // Child stack contains an entry address and the sole argument.
        // clone shares memory, descriptors and handlers, sets parent_tid
        // before publishing the child and clears child_tid on final exit.
        self.raw(&[
            0x5a, 0x5e, 0x41, 0x58, 0x5f, 0x4c, 0x89, 0x46, 0xf8, 0x48, 0x89, 0x7e, 0xf0, 0x48,
            0x83, 0xee, 16, 0x49, 0x89, 0xd2, 0xbf, 0x00, 0x0f, 0x35, 0x00,
        ]);
        self.syscall(56, 0);
        self.raw(&[0x48, 0x85, 0xc0, 0x0f, 0x85]);
        let parent = self.hole();
        self.raw(&[
            0x58, 0x48, 0x8b, 0x1c, 0x24, 0x41, 0xba, 1, 0, 0, 0, 0xff, 0xd0, 0x31, 0xff,
        ]);
        self.syscall(60, 1);
        self.here(parent);
    }
    fn switch_thread(&mut self) {
        // The stack holds all live temporaries across a trap. Save the
        // continuation, stack, frame, thread token and floating environment.
        self.raw(&[
            0x58, 0x5a, 0x5e, 0x5f, 0x59, 0x48, 0x89, 0x21, 0x48, 0x89, 0x69, 8, 0x4c, 0x8d, 0x05,
        ]);
        let resume = self.hole();
        self.raw(&[
            0x4c, 0x89, 0x41, 16, 0x48, 0x89, 0x59, 24, 0x0f, 0xae, 0x59, 32, 0x48, 0x83, 0x3f, 0,
            0x0f, 0x84,
        ]);
        let first = self.hole();
        self.raw(&[
            0x48, 0x8b, 0x27, 0x48, 0x8b, 0x6f, 8, 0x48, 0x8b, 0x5f, 24, 0x0f, 0xae, 0x57, 32,
            0xff, 0x67, 16,
        ]);
        self.here(first);
        self.raw(&[
            0x48, 0x89, 0xd3, 0x48, 0x89, 0xf4, 0x52, 0x41, 0xba, 1, 0, 0, 0, 0xff, 0xd0, 0x0f,
            0x0b,
        ]);
        self.here(resume);
        self.raw(&[0x31, 0xc0]);
    }
}
