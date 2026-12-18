//! Windows on AArch64. Only integer and pointer arguments cross the
//! system boundary. RustCC never uses the platform register X18.
use super::*;

impl Arm<'_> {
    pub(super) fn win_runtime(&mut self, name: &str, n: u32) {
        self.e.imports.push((self.pos(), name.into()));
        self.emit(0x94000000);
        self.add(31, 31, n as i64 * 16);
    }
    pub(super) fn windows_trap(&mut self, s: Sys) -> bool {
        use Sys::*;
        match s {
            GetFp | SetFp | Argc | Argv | Env | Heap | HeapExtent | Thread | Save | Restore => {
                return false;
            }
            Parallel => self.imm(0, 2),
            Scheduler | Context => {
                self.add(31, 31, if s == Scheduler { 16 } else { 80 });
                self.imm(0, 0);
            }
            _ => {
                if s == WaitThread {
                    self.add(31, 31, 32);
                }
                let (name, n) = pe::binding(s);
                self.win_runtime(name, n);
            }
        }
        true
    }
}

pub(in crate::compiler::native) fn win_api(e: &mut Encoder, n: usize) -> usize {
    let mut a = Arm {
        e,
        pushed: None,
        locals: locals::Locals::default(),
    };
    a.code(&[0xa9bf7bfd, 0x910003fd]);
    // First eight arguments in X0..X7, then consecutive stack slots.
    // Incoming C arguments have a 16-byte stride and are reversed.
    let extra = (n.saturating_sub(8) * 8).next_multiple_of(16);
    a.add(31, 31, -(extra as i64));
    for i in 0..n {
        let reg = i.min(9) as u32;
        a.mem(true, K::UL, reg, 29, 16 * (n - i) as i64);
        if i >= 8 {
            a.mem(false, K::UL, reg, 31, 8 * (i - 8) as i64);
        }
    }
    let at = a.pos();
    a.code(&[0x90000010, 0x91000210, 0xf9400210, 0xd63f0200]); // IAT entry -> X16
    a.ret();
    at
}

pub(in crate::compiler::native) fn win_thread(e: &mut Encoder) {
    let mut a = Arm {
        e,
        pushed: None,
        locals: locals::Locals::default(),
    };
    // CreateThread supplies a pointer to the five words in win_spawn.
    for i in 0..4 {
        a.mem(true, K::UL, 19 + i, 0, 8 * i as i64);
    }
    a.mem(true, K::UL, 16, 0, 32);
    a.push(19);
    a.imm(15, 1);
    a.emit(0xd63f0200);
    a.emit(0xd4200000); // the C entry exits via ExitThread
}
