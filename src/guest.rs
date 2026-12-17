//! RustLinux 0.12 x86-64 guest. Each invocation owns one arena until exit.
use core::{
    alloc::{GlobalAlloc, Layout},
    ffi::CStr,
    ptr,
    sync::atomic::{AtomicUsize, Ordering},
};
use rustcc::{Target, compile};

const CAP: usize = 1280 * 1024;
static mut ARENA: [u8; CAP] = [0; CAP];
struct Arena(AtomicUsize);
#[global_allocator]
static HEAP: Arena = Arena(AtomicUsize::new(0));

// SAFETY: allocations are aligned and disjoint, and never recycled while live.
unsafe impl GlobalAlloc for Arena {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let base = (&raw mut ARENA).cast::<u8>();
        let mut start = 0;
        let reserved = self
            .0
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |used| {
                let aligned = base
                    .addr()
                    .checked_add(used)?
                    .checked_next_multiple_of(layout.align())?;
                start = aligned - base.addr();
                start.checked_add(layout.size()).filter(|&end| end <= CAP)
            });
        if reserved.is_err() {
            return ptr::null_mut();
        }
        base.wrapping_add(start)
    }
    // SAFETY: the entire arena is reclaimed on exit, with no reuse here.
    unsafe fn dealloc(&self, _p: *mut u8, _layout: Layout) {}
}

fn syscall(op: usize, a: usize, b: usize, c: usize) -> isize {
    let result: isize;
    // SAFETY: the RustLinux trap preserves all registers except RAX and
    // checks each user buffer. Call sites keep buffers live through the trap.
    unsafe {
        core::arch::asm!("int 0x80",inlateout("rax") op=>result,
        in("rdi")a,in("rsi")b,in("rdx")c);
    }
    result
}
fn exit(code: usize) -> ! {
    syscall(1, code, 0, 0);
    loop {
        core::hint::spin_loop();
    }
}
fn write(fd: usize, mut data: &[u8]) -> bool {
    while !data.is_empty() {
        let n = syscall(4, fd, data.as_ptr() as usize, data.len().min(4096));
        if n <= 0 {
            return false;
        }
        data = &data[n as usize..];
    }
    true
}
fn fail(msg: &str) -> ! {
    if !write(2, msg.as_bytes()) || !write(2, b"\n") {
        exit(2);
    }
    exit(1)
}
#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    fail("rcc: internal error or arena exhausted")
}

#[unsafe(no_mangle)]
extern "C" fn _start(argc: usize, argv: *const *const u8) -> ! {
    if argc != 4 {
        fail("usage: rcc file.c -o executable");
    }
    // SAFETY: the guest loader supplies exactly argc valid NUL-terminated
    // strings above the initial stack. Only indices 1 through 3 are used.
    let arg = |i: usize| unsafe { CStr::from_ptr((*argv.add(i)).cast()) };
    if arg(2).to_bytes() != b"-o" {
        fail("usage: rcc file.c -o executable");
    }
    let src = arg(1);
    let dest = arg(3);
    let fd = syscall(5, src.as_ptr() as usize, 0, 0);
    if fd < 0 {
        fail("rcc: cannot open input");
    }
    let mut input = [0u8; 8193];
    let mut pos = 0;
    loop {
        let n = syscall(
            3,
            fd as usize,
            input[pos..].as_mut_ptr() as usize,
            (input.len() - pos).min(4096),
        );
        if n < 0 {
            fail("rcc: read error");
        }
        if n == 0 {
            break;
        }
        pos += n as usize;
        if pos == input.len() {
            fail("rcc: input exceeds 8 KiB");
        }
    }
    syscall(6, fd as usize, 0, 0);
    let Ok(source) = core::str::from_utf8(&input[..pos]) else {
        fail("rcc: invalid UTF-8");
    };
    let bytes = match compile(source, Target::RustLinux) {
        Ok(bytes) => bytes,
        Err(e) => fail(&e.render(src.to_str().unwrap_or("input"), source)),
    };
    // O_EXCL prevents an alias of the source from being truncated.
    let output = syscall(5, dest.as_ptr() as usize, 1 | 0o100 | 0o200, 0o755);
    if output < 0 {
        fail("rcc: cannot create output, use a new filename");
    }
    let complete = write(output as usize, &bytes);
    if syscall(6, output as usize, 0, 0) < 0 || !complete {
        syscall(10, dest.as_ptr() as usize, 0, 0);
        fail("rcc: write failed");
    }
    exit(0)
}
