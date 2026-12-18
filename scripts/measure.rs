//! Linux benchmark helper. A child can inherit the launcher's
//! resident pages before exec. Keep this executable static and freestanding,
//! with no allocator, loader or standard-library startup. Measure all
//! compilers and their generated programs through this same path.
#![no_std]
#![no_main]
use core::arch::{asm, global_asm};
use core::mem::MaybeUninit;

#[cfg(target_arch = "riscv64")]
global_asm!(
    ".global _start",
    "_start:",
    "mv a0,sp",
    "call measure",
    "ebreak"
);
#[cfg(target_arch = "aarch64")]
global_asm!(
    ".global _start",
    "_start:",
    "mov x0,sp",
    "bl measure",
    "brk #0"
);
#[cfg(target_arch = "x86_64")]
global_asm!(
    ".global _start",
    "_start:",
    "mov rdi,rsp",
    "and rsp,-16",
    "call measure",
    "ud2",
);

#[cfg(target_arch = "x86_64")]
mod abi {
    pub const READ: usize = 0;
    pub const WRITE: usize = 1;
    pub const PTRACE: usize = 101;
    pub const OPENAT: usize = 257;
    pub const DUP3: usize = 292;
    pub const CLONE: usize = 56;
    pub const EXECVE: usize = 59;
    pub const EXIT: usize = 60;
    pub const WAIT4: usize = 61;
    pub const CLOCK_GETTIME: usize = 228;
}
#[cfg(any(target_arch = "aarch64", target_arch = "riscv64"))]
mod abi {
    pub const READ: usize = 63;
    pub const WRITE: usize = 64;
    pub const PTRACE: usize = 117;
    pub const OPENAT: usize = 56;
    pub const DUP3: usize = 24;
    pub const CLONE: usize = 220;
    pub const EXECVE: usize = 221;
    pub const EXIT: usize = 93;
    pub const WAIT4: usize = 260;
    pub const CLOCK_GETTIME: usize = 113;
}
use abi::*;
const AT_FDCWD: usize = (-100isize) as usize;
const TRACEME: usize = 0;
const SETOPTIONS: usize = 0x4200;
const TRACEEXIT: usize = 0x40;
const CONT: usize = 7;
const EVENT_EXIT: i32 = 6;
const SIGTRAP: i32 = 5;
#[cfg(target_arch = "riscv64")]
unsafe fn syscall(number: usize, a: usize, b: usize, c: usize, d: usize) -> isize {
    let result: isize;
    // SAFETY: Linux uses a7 for the syscall number, and a0..a4 for
    // these arguments. clone's unused child_tid pointer is null.
    unsafe {
        asm!("ecall",in("a7")number,inlateout("a0")a=>result,in("a1")b,in("a2")c,in("a3")d,in("a4")0usize);
    }
    result
}
#[cfg(target_arch = "aarch64")]
unsafe fn syscall(number: usize, a: usize, b: usize, c: usize, d: usize) -> isize {
    let result: isize;
    // SAFETY: Native Linux syscall ABI. Each caller supplies the pointers
    // and sizes for its operation. x4 is the unused child_tid for clone.
    unsafe {
        asm!("svc #0",in("x8")number,inlateout("x0")a=>result,in("x1")b,
            in("x2")c,in("x3")d,in("x4")0usize);
    }
    result
}
#[cfg(target_arch = "x86_64")]
unsafe fn syscall(number: usize, a: usize, b: usize, c: usize, d: usize) -> isize {
    let result: isize;
    // SAFETY: Linux x86-64 system call ABI. All pointers are supplied by
    // callers. In particular rcx and r11 are overwritten by syscall.
    unsafe {
        asm!("syscall", inlateout("rax") number=>result, in("rdi") a, in("rsi") b,
            in("rdx") c, in("r10") d, lateout("rcx") _, lateout("r11") _);
    }
    result
}
fn exit(status: usize) -> ! {
    // SAFETY: This process has just one thread. SYS_exit never returns.
    unsafe {
        #[cfg(target_arch = "x86_64")]
        asm!("syscall", "ud2", in("rax") EXIT,in("rdi") status, options(noreturn));
        #[cfg(target_arch = "riscv64")]
        asm!("ecall","ebreak", in("a7") EXIT,in("a0") status,options(noreturn));
        #[cfg(target_arch = "aarch64")]
        asm!("svc #0", "brk #0", in("x8") EXIT,in("x0") status, options(noreturn));
    }
}
fn fail(msg: &str) -> ! {
    // SAFETY: The message remains live for the duration of write.
    unsafe {
        syscall(WRITE, 2, msg.as_ptr() as usize, msg.len(), 0);
    }
    exit(125)
}
#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    fail("measure: internal error\n")
}
fn now() -> usize {
    let mut ts = [0usize; 2];
    // SAFETY: A Linux timespec is two 64-bit words. CLOCK_MONOTONIC = 1.
    if unsafe { syscall(CLOCK_GETTIME, 1, ts.as_mut_ptr() as usize, 0, 0) } != 0 {
        fail("measure: clock_gettime failed\n")
    }
    ts[0] * 1_000_000_000 + ts[1]
}
fn decimal(mut value: usize, buf: &mut [u8], mut end: usize) -> usize {
    loop {
        end -= 1;
        buf[end] = b'0' + (value % 10) as u8;
        value /= 10;
        if value == 0 {
            return end;
        }
    }
}

// Read a stable rollup with the benchmark stopped at its exit event. This
// is a separate invocation, never included in the performance timing.
fn resident(pid: usize) -> Option<usize> {
    let mut path = [0u8; 48];
    let i = decimal(pid, &mut path, 24);
    path[i - 6..i].copy_from_slice(b"/proc/");
    path[24..37].copy_from_slice(b"/smaps_rollup");
    let mut buf = [0u8; 1024];
    // SAFETY: path is zero terminated and the read buffer has the stated
    // capacity. Only one such fd is opened and the helper then exits.
    let n = unsafe {
        let fd = syscall(OPENAT, AT_FDCWD, path[i - 6..].as_ptr() as usize, 0, 0);
        if fd < 0 {
            return None;
        }
        syscall(READ, fd as usize, buf.as_mut_ptr() as usize, buf.len(), 0)
    };
    if n <= 0 {
        return None;
    }
    core::str::from_utf8(&buf[..n as usize])
        .ok()?
        .lines()
        .find_map(|line| line.strip_prefix("Rss:"))?
        .split_ascii_whitespace()
        .next()?
        .parse()
        .ok()
}
fn resume(pid: usize, status: i32, started: &mut bool, resident_kib: &mut Option<usize>) {
    let signal = (status >> 8) & 255;
    let mut deliver = signal;
    // SAFETY: The only traced process is our single direct child, which
    // opted into tracing before exec. These requests use integer options.
    unsafe {
        if !*started && signal == SIGTRAP {
            *started = true;
            syscall(PTRACE, SETOPTIONS, pid, 0, TRACEEXIT);
            deliver = 0;
        } else if status >> 16 == EVENT_EXIT {
            *resident_kib = resident(pid);
            deliver = 0;
        }
        if syscall(PTRACE, CONT, pid, 0, deliver as usize) < 0 {
            fail("measure: cannot resume child\n");
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn measure(stack: *const usize) -> ! {
    // SAFETY: _start passes the Linux initial stack, consisting of argc,
    // argv, NULL, envp, NULL, auxv. No strings or pointers are modified.
    let (out, args, env, profile) = unsafe {
        if *stack < 3 {
            fail("usage: measure CAPTURE EXECUTABLE [ARG ...]\n");
        }
        let profile = core::ffi::CStr::from_ptr((*stack.add(2)) as *const _) == c"--exit-rss";
        if profile && *stack < 4 {
            fail("measure: missing executable\n");
        }
        let offset = usize::from(profile);
        (
            *stack.add(2 + offset),
            stack.add(3 + offset),
            stack.add(*stack + 2),
            profile,
        )
    };
    // SAFETY: out is the capture pathname. O_CLOEXEC closes the extra fd
    // when the new program starts. Its stdin is /dev/null from the script.
    let fd = unsafe { syscall(OPENAT, AT_FDCWD, out, 1 | 64 | 512 | 0x80000, 0o644) };
    if fd < 0 {
        fail("measure: cannot create capture\n");
    }
    let start = now();
    // SAFETY: This freestanding process has no threads or shared locks.
    let pid = unsafe { syscall(CLONE, 17, 0, 0, 0) };
    if pid < 0 {
        fail("measure: fork failed\n");
    }
    if pid == 0 {
        // SAFETY: args and env are the null-terminated vectors above.
        unsafe {
            if syscall(DUP3, fd as usize, 1, 0, 0) < 0 {
                fail("measure: dup3 failed\n");
            }
            if profile {
                // Restricted environments can decline. The same program
                // still runs, with its optional exit sample reported as NA.
                syscall(PTRACE, TRACEME, 0, 0, 0);
            }
            syscall(EXECVE, *args, args as usize, env as usize, 0);
        }
        fail("measure: execve failed\n");
    }
    let mut status = 0i32;
    let mut resident_kib = None;
    let mut started = false;
    // struct rusage starts with two timeval fields and ru_maxrss in KiB.
    let mut usage = MaybeUninit::<[usize; 18]>::uninit();
    loop {
        // SAFETY: wait4 writes one wait status and one complete rusage.
        let rc = unsafe {
            syscall(
                WAIT4,
                pid as usize,
                (&raw mut status) as usize,
                0,
                usage.as_mut_ptr() as usize,
            )
        };
        if rc == pid {
            if profile && status & 255 == 127 {
                resume(pid as usize, status, &mut started, &mut resident_kib);
                continue;
            }
            break;
        }
        if rc != -4 {
            fail("measure: wait4 failed\n");
        }
    }
    let us = (now() - start) / 1000;
    if status != 0 {
        fail("measure: child failed\n");
    }
    // SAFETY: successful wait4 initialized the entire result.
    let kib = unsafe { usage.assume_init()[4] };
    let mut buf = [b' '; 44];
    buf[43] = b'\n';
    let i = if profile {
        match resident_kib {
            Some(n) => decimal(n, &mut buf, 43),
            None => {
                buf[41..43].copy_from_slice(b"NA");
                41
            }
        }
    } else {
        let mid = decimal(kib, &mut buf, 43);
        decimal(us, &mut buf, mid - 1)
    };
    // SAFETY: The byte slice is initialized and live throughout write.
    let output = &buf[i..];
    if unsafe { syscall(WRITE, 1, output.as_ptr() as usize, output.len(), 0) }
        != output.len() as isize
    {
        exit(125);
    }
    exit(0)
}
