//! RustLinux 0.12 x86-64 guest. Each invocation owns one arena until exit.
use core::{
    alloc::{GlobalAlloc, Layout},
    ffi::CStr,
    ptr,
    sync::atomic::{AtomicPtr, AtomicUsize, Ordering},
};
extern crate alloc;
use rustcc::{Preprocessor, Target, build_units};

const CAP: usize = 1536 * 1024;
static mut ARENA: [u8; CAP] = [0; CAP];
// RustLinux runs this executable in a single-threaded address space.
static FREE: [AtomicPtr<u8>; 21] = [const { AtomicPtr::new(ptr::null_mut()) }; 21];
struct Arena(AtomicUsize);

fn class(layout: Layout) -> Option<(usize, &'static AtomicPtr<u8>)> {
    let size = layout.size().max(8).checked_next_power_of_two()?;
    Some((size, FREE.get(size.trailing_zeros() as usize)?))
}
#[global_allocator]
static HEAP: Arena = Arena(AtomicUsize::new(0));

// SAFETY: allocations are aligned and disjoint, and never recycled while live.
unsafe impl GlobalAlloc for Arena {
    // SAFETY: GlobalAlloc requires a nonzero valid layout. Only blocks
    // returned by dealloc with the same rounded size are reused.
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let Some((size, head)) = class(layout) else {
            return ptr::null_mut();
        };
        if layout.align() <= 8 {
            let node = head.load(Ordering::Relaxed);
            if !node.is_null() {
                // SAFETY: single-threaded, and free blocks have an aligned link.
                let next = unsafe { node.cast::<*mut u8>().read() };
                head.store(next, Ordering::Relaxed);
                return node;
            }
        }
        let base = (&raw mut ARENA).cast::<u8>();
        let mut start = 0;
        let reserved = self
            .0
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |used| {
                let aligned = base
                    .addr()
                    .checked_add(used)?
                    .checked_next_multiple_of(layout.align().max(8))?;
                start = aligned - base.addr();
                start.checked_add(size).filter(|&end| end <= CAP)
            });
        if reserved.is_err() {
            return ptr::null_mut();
        }
        base.wrapping_add(start)
    }
    // SAFETY: the caller returns a live block of the original layout.
    unsafe fn dealloc(&self, p: *mut u8, layout: Layout) {
        if layout.align() <= 8
            && let Some((_, head)) = class(layout)
        {
            // SAFETY: the block is exclusively ours and holds at least one pointer.
            unsafe {
                p.cast::<*mut u8>().write(head.load(Ordering::Relaxed));
            }
            head.store(p, Ordering::Relaxed);
        }
    }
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
    let usage = "usage: rcc [-std=c89|c99|c11|c17|c23] [-pedantic-errors] file.c -o executable";
    if argc < 4 {
        fail(usage);
    }
    // SAFETY: the loader supplies argc valid NUL-terminated strings above
    // the initial stack. The checked argument count covers all indices.
    let arg = |i: usize| unsafe { CStr::from_ptr((*argv.add(i)).cast()) };
    let mut language = rustcc::LanguageOptions::default();
    for i in 1..argc - 3 {
        match language.parse(arg(i).to_str().unwrap_or("")) {
            Ok(true) => {}
            Ok(false) => fail(usage),
            Err(e) => fail(&e.message),
        }
    }
    if arg(argc - 2).to_bytes() != b"-o" {
        fail(usage);
    }
    let src = arg(argc - 3);
    let dest = arg(argc - 1);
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
    let mut pp = match Preprocessor::new(language.dialect()) {
        Ok(pp) => pp,
        Err(e) => fail(&e.message),
    };
    pp.timestamp = Some(syscall(13, 0, 0, 0).max(0) as u64);

    let result = pp
        .process(source, src.to_str().unwrap_or("input"), 0)
        .and_then(|tokens| build_units(alloc::vec![tokens], false))
        .and_then(|mut program| {
            for w in pp.warnings.into_iter().chain(program.take_warnings()) {
                let text = w.render_as(src.to_str().unwrap_or("input"), source, "warning");
                if !write(2, text.as_bytes()) || !write(2, b"\n") {
                    exit(2);
                }
            }
            program.optimize();
            program.executable(Target::RustLinux)
        });
    let bytes = match result {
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
