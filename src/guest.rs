//! RustLinux 0.12 x86-64 guest. Each invocation owns one arena until exit.
use core::{
    alloc::{GlobalAlloc, Layout},
    ffi::CStr,
    ptr,
    sync::atomic::{AtomicPtr, AtomicUsize, Ordering},
};
extern crate alloc;
use alloc::{ffi::CString, vec::Vec};
use rustcc::{Preprocessor, Target, build_units};

const CAP: usize = 1408 * 1024;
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
    write(2, b"rcc: internal error or arena exhausted\n");
    exit(101)
}

fn read_file(path: &str, limit: usize) -> Option<Vec<u8>> {
    let path = CString::new(path).ok()?;
    let fd = syscall(5, path.as_ptr() as usize, 0, 0);
    if fd < 0 {
        return None;
    }
    let mut bytes = Vec::new();
    let mut buf = [0; 1024];
    while bytes.len() < limit {
        let n = syscall(
            3,
            fd as usize,
            buf.as_mut_ptr() as usize,
            buf.len().min(limit - bytes.len()),
        );
        if n < 0 {
            fail("rcc: read error");
        }
        if n == 0 {
            break;
        }
        bytes.extend_from_slice(&buf[..n as usize]);
    }
    syscall(6, fd as usize, 0, 0);
    Some(bytes)
}
#[unsafe(no_mangle)]
extern "C" fn _start(argc: usize, argv: *const *const u8) -> ! {
    let usage =
        "usage: rcc [-std=c23] [-pedantic-errors] [-O0|-O1|-O2] [-Idir] file.c -o executable";
    if argc < 4 {
        fail(usage);
    }
    // SAFETY: the loader supplies argc valid NUL-terminated strings above
    // the initial stack. The checked argument count covers all indices.
    let arg = |i: usize| unsafe { CStr::from_ptr((*argv.add(i)).cast()) };
    let mut includes = Vec::new();
    let mut level = 1;
    for i in 1..argc - 3 {
        let option = arg(i).to_str().unwrap_or("");
        if let Some(dir) = option.strip_prefix("-I").filter(|s| !s.is_empty()) {
            includes.push(dir.into());
            continue;
        }
        if let Some(opt) = option.strip_prefix("-O") {
            level = match opt {
                "0" => 0,
                "1" => 1,
                "2" => 2,
                _ => fail(usage),
            };
            continue;
        }
        match rustcc::standard_option(option) {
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
    let path = src
        .to_str()
        .unwrap_or_else(|_| fail("rcc: invalid input path"));
    let input = read_file(path, usize::MAX).unwrap_or_else(|| fail("rcc: cannot open input"));
    let source = core::str::from_utf8(&input).unwrap_or_else(|_| fail("rcc: invalid UTF-8"));
    let mut pp = match Preprocessor::new() {
        Ok(pp) => pp,
        Err(e) => fail(&e.message),
    };
    pp.reader = Some(read_file);
    pp.includes = includes;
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
            match level {
                1 => program.optimize(),
                2 => program.optimize_size_and_calls(),
                _ => {}
            }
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
