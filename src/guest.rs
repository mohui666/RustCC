//! RustLinux 0.12 x86-64 guest. Each invocation owns one arena until exit.
use crate::arena::Arena;
use core::ffi::CStr;
extern crate alloc;
use alloc::{ffi::CString, vec::Vec};
use rustcc::{Preprocessor, Target, build_units};

#[global_allocator]
static HEAP: Arena = Arena::new();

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
fn panic(info: &core::panic::PanicInfo<'_>) -> ! {
    use core::fmt::Write;
    struct Stderr;
    impl Write for Stderr {
        fn write_str(&mut self, s: &str) -> core::fmt::Result {
            write(2, s.as_bytes());
            Ok(())
        }
    }
    if let Some((wanted, free, largest)) = HEAP.shortage() {
        let _ = writeln!(
            Stderr,
            "rcc: out of memory, requested {wanted} bytes, {free} free, largest block {largest}"
        );
        exit(1)
    }
    if let Some(at) = info.location() {
        let _ = writeln!(Stderr, "rcc: internal error at {}:{}", at.file(), at.line());
    } else {
        write(2, b"rcc: internal error\n");
    }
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
    let base = syscall(45, 0, 0, 0);
    let end = Target::RUSTLINUX_HEAP_END;
    if base <= 0 || base as usize >= end || syscall(45, end, 0, 0) != end as isize {
        fail("rcc: no address space available above the compiler image");
    }
    // SAFETY: brk grants this process the page-aligned range above its ELF
    // segments. No other allocator touches it. Pages are faulted in on demand.
    unsafe {
        HEAP.initialize(
            core::ptr::with_exposed_provenance_mut(base as usize),
            end - base as usize,
        );
    }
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
    let source =
        alloc::string::String::from_utf8(input).unwrap_or_else(|_| fail("rcc: invalid UTF-8"));
    let mut pp = match Preprocessor::for_target(Target::RustLinux) {
        Ok(pp) => pp,
        Err(e) => fail(&e.message),
    };
    pp.reader = Some(read_file);
    pp.includes = includes;
    pp.timestamp = Some(syscall(13, 0, 0, 0).max(0) as u64);

    let mut sources = rustcc::SourceMap::default();
    let tokens = sources.process(&mut pp, source, path);
    let warnings = core::mem::take(&mut pp.warnings);
    drop(pp);
    let result = tokens
        .and_then(|tokens| build_units(alloc::vec![tokens], false))
        .and_then(|mut program| {
            for w in warnings.into_iter().chain(program.take_warnings()) {
                let text = sources.render(&w, "warning");
                if !write(2, text.as_bytes()) || !write(2, b"\n") {
                    exit(2);
                }
            }
            match level {
                1 => program.optimize(),
                2 => program.optimize_size_and_calls(),
                _ => {}
            }
            program.into_executable(Target::RustLinux)
        });
    let bytes = match result {
        Ok(bytes) => bytes,
        Err(e) => fail(&sources.render(&e, "error")),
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
