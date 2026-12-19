//! Windows PE executable writer. All program references are PC relative.
//! The OS binds the kernel32 import address table. RustCC compiles the
//! Windows adapter from C and only emits its reachable functions.
use super::*;
use crate::compiler::{parser::Compiler, pp::Preprocessor};
use alloc::{collections::BTreeMap, string::String};

pub(super) fn machine(t: Target) -> usize {
    match t.arch {
        Architecture::X86_64 => 0x8664,
        Architecture::Riscv64 => unreachable!(),
        Architecture::Aarch64 => 0xaa64,
    }
}
pub(super) fn binding(s: Sys) -> (&'static str, u32) {
    use Sys::*;
    match s {
        Spawn => ("win_spawn", 4),
        ThreadExit => ("win_thread_exit", 0),
        WaitThread | Yield => ("win_yield", 0),
        Sleep => ("win_sleep", 2),
        Map => ("win_map", 1),
        Unmap => ("win_unmap", 2),
        Read => ("win_read", 3),
        Write => ("win_write", 3),
        Open => ("win_open", 3),
        Seek => ("win_seek", 3),
        Terminal => ("win_terminal", 2),
        Close => ("win_close", 1),
        Rename => ("win_rename", 2),
        Delete => ("win_delete", 1),
        Clock => ("win_clock", 0),
        Time => ("win_time", 0),
        Now => ("win_now", 1),
        Resolution => ("win_res", 1),
        Shell => ("win_shell", 1),
        Exit => ("ExitProcess", 1),

        _ => unreachable!(),
    }
}
pub(super) fn startup(
    e: &mut Encoder,
    n: usize,
    main: usize,
    finish: Option<usize>,
    inits: usize,
) -> Result<()> {
    if n > 3 {
        return Err(error(0, "invalid main signature"));
    }
    e.cpu_features();
    e.raw(&[0xbb, 16, 0, 0, 0]);
    e.win_runtime("win_args", 0);
    e.raw(&[0x4c, 0x8b, 0x20, 0x4c, 0x8b, 0x68, 8, 0x4c, 0x8b, 0x70, 16]);
    e.save_process();
    for i in 0..inits {
        e.direct(i, 0);
    }
    for i in 0..n {
        e.raw(&[0x41, 0x54 + i as u8]);
    }
    e.direct(main, n);
    e.raw(&[0x50]);
    if let Some(id) = finish {
        e.direct(id, 0);
    }
    e.win_runtime("ExitProcess", 1);
    e.raw(&[0x0f, 0x0b]);
    Ok(())
}

impl Encoder {
    fn win_runtime(&mut self, name: &str, n: u32) {
        self.raw(&[0xe8]);
        let at = self.hole();
        self.imports.push((at, name.into()));
        self.pop_args(n);
    }
    pub(super) fn windows_trap(&mut self, s: Sys) -> bool {
        use Sys::*;
        let (name, n) = match s {
            GetFp | SetFp | Argc | Argv | Env | Heap | HeapExtent | Thread | Save | Restore => {
                return false;
            }
            Parallel => {
                self.raw(&[0xb8, 2, 0, 0, 0]);
                return true;
            }
            Context => {
                self.pop_args(5);
                self.raw(&[0x31, 0xc0]);
                return true;
            }
            Scheduler => {
                self.pop_args(1);
                self.raw(&[0x31, 0xc0]);
                return true;
            }
            _ => {
                if s == WaitThread {
                    self.pop_args(2);
                }
                binding(s)
            }
        };
        self.win_runtime(name, n);
        true
    }
    // Thunk from RustCC stack arguments to the Microsoft integer ABI.
    // RBP captures the incoming stack before dynamic alignment. The first
    // four arguments have 32 bytes of home space even when n < 4.
    fn win_api(&mut self, n: usize) -> Result<usize> {
        let area = i32::try_from((n.max(4) * 8).next_multiple_of(16))
            .map_err(|_| error(0, "Windows argument area overflow"))?;
        self.raw(&[0x55, 0x48, 0x89, 0xe5, 0x48, 0x83, 0xe4, 0xf0]);
        if area <= 127 {
            self.raw(&[0x48, 0x83, 0xec, area as u8]);
        } else {
            self.raw(&[0x48, 0x81, 0xec]);
            self.int(area);
        }
        for i in 0..n {
            let off = (n + 1 - i) * 8;
            let dest = [1, 2, 8, 9].get(i).copied().unwrap_or(0);
            self.raw(&[0x48 | ((dest & 8) >> 1), 0x8b]);
            let reg = (dest & 7) << 3;
            if off <= 127 {
                self.raw(&[0x45 | reg, off as u8]);
            } else {
                self.raw(&[0x85 | reg]);
                self.int(off as i32);
            }
            if i >= 4 {
                if i * 8 <= 127 {
                    self.raw(&[0x48, 0x89, 0x44, 0x24, (i * 8) as u8]);
                } else {
                    self.raw(&[0x48, 0x89, 0x84, 0x24]);
                    self.int((i * 8) as i32);
                }
            }
        }
        self.raw(&[0xff, 0x15]);
        let at = self.hole();
        self.raw(&[0xc9, 0xc3]);
        Ok(at)
    }
    fn win_thread(&mut self) {
        // CreateThread passes the context address in RCX. Tasks complete
        // via ExitThread, after the shared C code runs thread destructors.
        self.raw(&[0x49, 0x89, 0xca]);
        self.cpu_features();
        self.raw(&[
            0x49, 0x8b, 0x1a, 0x4d, 0x8b, 0x62, 8, 0x4d, 0x8b, 0x6a, 16, 0x4d, 0x8b, 0x72, 24,
            0x49, 0x8b, 0x42, 32, 0x53, 0x41, 0xba, 1, 0, 0, 0, 0xff, 0xd0, 0x0f, 0x0b,
        ]);
    }
}
struct Adapter {
    data: Vec<u8>,
    addresses: Vec<(usize, usize)>,
    imports: Vec<(usize, String)>,
}
fn adapter(e: &mut Encoder) -> Result<Adapter> {
    let src = include_str!("../../libc/windows.c");
    let mut pp = Preprocessor::for_target(e.target)?;
    let words = pp.process(src, "windows.c")?;
    let mut c = Compiler::default();
    c.runtime_unit(words)
        .map_err(|d| error(0, d.render("windows.c", src)))?;
    let mut m = c.finish(true)?;
    let by_name: BTreeMap<_, _> = m
        .funcs
        .iter()
        .enumerate()
        .map(|(i, f)| (f.name.clone(), i))
        .collect();
    let old = core::mem::take(&mut e.imports);
    let mut uses = Vec::new();
    let mut live = vec![false; m.funcs.len()];
    let mut arity = vec![0; m.funcs.len()];
    let mut work = Vec::new();
    for (pos, name) in old {
        let &id = by_name
            .get(&name)
            .ok_or_else(|| error(0, "unknown Windows adapter function"))?;
        if name == "ExitProcess" {
            arity[id] = 1;
        }
        work.push(id);
        uses.push((pos, id));
    }
    while let Some(id) = work.pop() {
        if core::mem::replace(&mut live[id], true) {
            continue;
        }
        let f = &mut m.funcs[id];
        f.optimize();
        for &op in &f.ops {
            match op {
                Direct(other, n, _) => {
                    arity[other] = n as usize;
                    work.push(other);
                }
                Func(other) => work.push(other),
                _ => {}
            }
        }
    }
    e.variadic = vec![false; m.funcs.len()];
    e.register_calls.clear();
    e.register_params = false;
    let base = e.globals.len();
    let mut starts = vec![0; m.funcs.len()];
    let mut imports = Vec::new();
    for (i, f) in m.funcs.iter().enumerate() {
        if !live[i] {
            continue;
        }
        starts[i] = e.bytes.len();
        if !f.ops.is_empty() {
            e.function(f)?;
        } else if f.name == "__entry" {
            if e.target.arch == Architecture::Aarch64 {
                aarch64::win_thread(e);
            } else {
                e.win_thread();
            }
        } else {
            let at = if e.target.arch == Architecture::Aarch64 {
                aarch64::win_api(e, arity[i])
            } else {
                e.win_api(arity[i])?
            };
            imports.push((at, f.name.clone()));
        }
    }
    uses.append(&mut e.functions);
    for (pos, id) in uses {
        e.relocate(pos, starts[id])?;
    }
    if !e.imports.is_empty() {
        return Err(error(0, "recursive Windows adapter"));
    }
    Ok(Adapter {
        data: m.data,
        addresses: e.globals.split_off(base),
        imports,
    })
}

const FILE: usize = 512;
const PAGE: usize = 4096;
fn w(out: &mut [u8], pos: usize, value: usize) {
    out[pos..pos + 2].copy_from_slice(&(value as u16).to_le_bytes());
}
fn d(out: &mut [u8], pos: usize, value: usize) {
    out[pos..pos + 4].copy_from_slice(&(value as u32).to_le_bytes());
}
fn q(out: &mut [u8], pos: usize, value: usize) {
    out[pos..pos + 8].copy_from_slice(&(value as u64).to_le_bytes());
}
fn align(out: &mut Vec<u8>, n: usize) {
    out.resize(out.len().next_multiple_of(n), 0);
}
fn section(
    out: &mut [u8],
    slot: usize,
    name: &[u8],
    rva: usize,
    size: usize,
    raw: (usize, usize),
    flags: usize,
) {
    let at = 392 + 40 * slot;
    out[at..at + name.len()].copy_from_slice(name);
    d(out, at + 8, size);
    d(out, at + 12, rva);
    d(out, at + 16, raw.1);
    d(out, at + 20, raw.0);
    d(out, at + 36, flags);
}
pub(super) fn image(mut e: Encoder, data: &[u8]) -> Result<Vec<u8>> {
    let adapter = adapter(&mut e)?;
    let code = e.bytes.len();
    let ro = code.next_multiple_of(PAGE);
    let mut r = adapter.data;
    for (at, pos) in adapter.addresses {
        e.relocate(at, ro + pos)?;
    }
    align(&mut r, 8);
    let dir = r.len();
    let lookup = dir + 40;
    let bytes = 8 * (adapter.imports.len() + 1);
    let iat = lookup + bytes;
    let dll = iat + bytes;
    r.resize(dll, 0);
    r.extend_from_slice(b"KERNEL32.dll\0");
    let rva = PAGE + ro;
    d(&mut r, dir, rva + lookup);
    d(&mut r, dir + 12, rva + dll);
    d(&mut r, dir + 16, rva + iat);
    for (i, (at, name)) in adapter.imports.into_iter().enumerate() {
        align(&mut r, 2);
        let hint = r.len();
        r.extend_from_slice(&[0, 0]);
        r.extend_from_slice(name.as_bytes());
        r.push(0);
        q(&mut r, lookup + 8 * i, rva + hint);
        q(&mut r, iat + 8 * i, rva + hint);
        e.relocate(at, ro + iat + 8 * i)?;
    }
    // All actual references are PC relative. An empty relocation block
    // declares that the loader may rebase the image without rewriting code.
    align(&mut r, 4);
    let reloc = r.len();
    r.resize(reloc + 12, 0);
    d(&mut r, reloc, PAGE);
    d(&mut r, reloc + 4, 12);
    let globals = ro + r.len().next_multiple_of(PAGE);
    for (at, pos) in core::mem::take(&mut e.globals) {
        e.relocate(at, globals + pos)?;
    }
    let init = data.iter().rposition(|&x| x != 0).map_or(0, |i| i + 1);
    let mem = e.heap + if e.needs_heap { 512 * 1024 } else { 0 };
    let size = (PAGE + globals + mem).next_multiple_of(PAGE);
    if size > i32::MAX as usize {
        return Err(error(0, "PE image too large"));
    }
    let mut out = vec![0; FILE];
    out[..2].copy_from_slice(b"MZ");
    d(&mut out, 60, 128);
    out[128..132].copy_from_slice(b"PE\0\0");
    w(&mut out, 132, machine(e.target));
    w(&mut out, 134, 3);
    w(&mut out, 148, 240);
    w(&mut out, 150, 0x22);
    let h = &mut out[152..392];
    w(h, 0, 0x20b);
    h[2] = 1;
    d(h, 4, code.next_multiple_of(FILE));
    d(
        h,
        8,
        init.next_multiple_of(FILE) + r.len().next_multiple_of(FILE),
    );
    d(h, 12, mem.saturating_sub(init));
    d(h, 16, PAGE);
    d(h, 20, PAGE);
    q(h, 24, 0x140000000);
    d(h, 32, PAGE);
    d(h, 36, FILE);
    w(h, 40, 6);
    w(h, 48, 6);
    d(h, 56, size);
    d(h, 60, FILE);
    w(h, 68, 3);
    w(h, 70, 0x8160);
    q(h, 72, 8 << 20);
    q(h, 80, 8 << 20);
    q(h, 88, 1 << 20);
    q(h, 96, 4096);
    d(h, 108, 16);
    for (slot, offset, len) in [(1, dir, 40), (5, reloc, 12), (12, iat, bytes)] {
        d(h, 112 + 8 * slot, rva + offset);
        d(h, 116 + 8 * slot, len);
    }
    section(
        &mut out,
        0,
        b".text",
        PAGE,
        code,
        (FILE, code.next_multiple_of(FILE)),
        0x60000020,
    );
    out.extend_from_slice(&e.bytes);
    align(&mut out, FILE);
    let at = out.len();
    section(
        &mut out,
        1,
        b".rdata",
        rva,
        r.len(),
        (at, r.len().next_multiple_of(FILE)),
        0x40000040,
    );
    out.extend_from_slice(&r);
    align(&mut out, FILE);
    let at = if init == 0 { 0 } else { out.len() };
    section(
        &mut out,
        2,
        b".data",
        PAGE + globals,
        mem,
        (at, init.next_multiple_of(FILE)),
        0xc0000040,
    );
    out.extend_from_slice(&data[..init]);
    align(&mut out, FILE);
    Ok(out)
}
