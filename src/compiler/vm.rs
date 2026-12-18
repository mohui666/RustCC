//! Interpreter with byte-addressed C memory. Pointers are offsets, never
//! addresses in the host process. The file namespace lives for one run.
use super::ir::{A, Bytes, K, Module, Op::*, Sys};
use crate::{Diagnostic, Result, error};
use alloc::{collections::BTreeMap, string::String, vec, vec::Vec};
#[derive(Clone, Copy, Default)]
struct Frame {
    id: usize,
    pc: usize,
    base: usize,
    end: usize,
    va: usize,
    discard: bool,
}
struct Task {
    stack: Vec<i64>,
    calls: Vec<Frame>,
    sp: usize,
    limit: usize,
    thread: i64,
    fp: i64,
}
struct Vm<'a> {
    module: &'a Module,
    labels: Vec<Vec<usize>>,
    mem: Vec<u8>,
    sp: usize,
    limit: usize,
    thread: i64,
    tasks: BTreeMap<usize, Task>,
    stack: Vec<i64>,
    calls: Vec<Frame>,
    out: Vec<u8>,
    heap: usize,
    maps: BTreeMap<usize, usize>,
    map_base: usize,
    fds: BTreeMap<i64, (Vec<u8>, usize)>,
    files: BTreeMap<Vec<u8>, Vec<u8>>,
    jumps: BTreeMap<usize, Task>,
    process: [i64; 3],
    steps: u64,
    scheduler: Option<usize>,
    next_tick: u64,
    fp: i64,
    started: std::time::Instant,
}
fn fault() -> Diagnostic {
    error(0, "invalid memory or evaluation stack access")
}
fn offset(v: i64) -> Result<usize> {
    usize::try_from(v).map_err(|_| fault())
}
fn strings(mem: &mut Vec<u8>, values: impl Iterator<Item = String>) -> i64 {
    let mut pointers = Vec::new();
    for value in values {
        pointers.push(mem.len());
        mem.extend_from_slice(value.as_bytes());
        mem.push(0);
    }
    mem.resize(mem.len().next_multiple_of(8), 0);
    let base = mem.len();
    for p in pointers.into_iter().chain([0]) {
        mem.extend_from_slice(&(p as u64).to_le_bytes());
    }
    base as i64
}
pub fn run(m: &Module, argv: &[String]) -> Result<(i32, Vec<u8>)> {
    let labels = m
        .funcs
        .iter()
        .map(|f| {
            let mut labels = vec![0; f.labels];
            for (i, op) in f.ops.iter().enumerate() {
                if let Label(n) = *op {
                    labels[n] = i;
                }
            }
            labels
        })
        .collect();
    let mut mem = m.data.to_vec();
    mem.resize(m.memory_size(), 0);
    let process = [
        argv.len() as i64,
        strings(&mut mem, argv.iter().cloned()),
        strings(
            &mut mem,
            std::env::vars_os()
                .map(|(k, v)| alloc::format!("{}={}", k.to_string_lossy(), v.to_string_lossy())),
        ),
    ];
    let heap = mem.len().next_multiple_of(16);
    if m.funcs
        .iter()
        .any(|f| f.ops.iter().any(|op| matches!(op, Trap(Sys::Heap))))
    {
        mem.resize(heap + 512 * 1024, 0);
    } else {
        mem.resize(heap, 0);
    }
    let mut vm = Vm {
        module: m,
        process,
        labels,
        sp: mem.len(),
        limit: 128 * 1024 * 1024,
        thread: 16,
        tasks: BTreeMap::new(),
        mem,
        stack: Vec::new(),
        calls: Vec::new(),
        heap,
        maps: BTreeMap::new(),
        map_base: 0,
        out: Vec::new(),
        fds: BTreeMap::new(),
        files: BTreeMap::new(),
        jumps: BTreeMap::new(),
        steps: 0,
        scheduler: None,
        next_tick: 0,
        fp: 0x1f80,
        started: std::time::Instant::now(),
    };
    let mut status = 0;
    for id in [Some(0), Some(m.main), m.finish].into_iter().flatten() {
        let count = m.funcs[id].params;
        vm.stack.extend_from_slice(&process[..count.min(3)]);
        vm.enter(id, count.min(3), false)?;
        let (code, exit) = vm.execute()?;
        if exit || id == m.main {
            status = code as i32;
        }
        if exit {
            break;
        }
    }
    Ok((status, vm.out))
}
impl Vm<'_> {
    fn pop(&mut self) -> Result<i64> {
        self.stack.pop().ok_or_else(fault)
    }
    fn ptr(&mut self) -> Result<usize> {
        offset(self.pop()?)
    }
    fn push(&mut self, x: i64) {
        self.stack.push(x);
    }
    fn range(&self, p: usize, n: usize) -> Result<core::ops::Range<usize>> {
        if p < 8 || p > self.mem.len() || n > self.mem.len() - p {
            return Err(fault());
        }
        Ok(p..p + n)
    }
    fn read(&self, p: usize, k: K) -> Result<i64> {
        let b = &self.mem[self.range(p, k.size())?];
        let x = match b.len() {
            1 => i64::from(b[0]),
            2 => i64::from(u16::from_le_bytes(b.try_into().unwrap())),
            4 => i64::from(u32::from_le_bytes(b.try_into().unwrap())),
            _ => i64::from_le_bytes(b.try_into().unwrap()),
        };
        Ok(k.normalize(x))
    }
    fn write(&mut self, p: usize, k: K, x: i64) -> Result<()> {
        let dst = self.range(p, k.size())?;
        self.mem[dst].copy_from_slice(&x.to_le_bytes()[..k.size()]);
        Ok(())
    }
    fn string(&self, p: usize) -> Result<Vec<u8>> {
        let bytes = self.mem.get(p..).ok_or_else(fault)?;
        let end = bytes.iter().position(|&x| x == 0).ok_or_else(fault)?;
        Ok(bytes[..end].to_vec())
    }
    // All stacks share one address space. Worker stacks live in their
    // reserved ranges in the arena and must not truncate another stack.
    fn grow_stack(&mut self, end: usize) -> Result<()> {
        if self.map_base != 0 && end > self.map_base && self.maps.is_empty() {
            self.map_base = 0;
        }
        if end > self.limit || self.map_base != 0 && end > self.map_base {
            return Err(error(0, "interpreter stack exhausted"));
        }
        if self.mem.len() < end {
            self.mem.resize(end, 0);
        }
        self.mem[self.sp..end].fill(0);
        self.sp = end;
        Ok(())
    }
    fn switch(&mut self) -> Result<()> {
        let entry = self.ptr()?.checked_sub(1).ok_or_else(fault)?;
        let thread = self.pop()?;
        let top = self.ptr()?;
        let to = self.ptr()?;
        let from = self.ptr()?;
        self.push(0);
        self.tasks.insert(
            from,
            Task {
                calls: core::mem::take(&mut self.calls),
                stack: core::mem::take(&mut self.stack),
                sp: self.sp,
                limit: self.limit,
                thread: self.thread,
                fp: self.fp,
            },
        );
        self.thread = thread;
        if let Some(t) = self.tasks.remove(&to).filter(|t| t.thread == thread) {
            self.sp = t.sp;
            self.limit = t.limit;
            self.calls = t.calls;
            self.stack = t.stack;
            self.fp = t.fp;
        } else {
            self.sp = top.checked_sub(24576).ok_or_else(fault)?;
            self.range(self.sp, 24576)?;
            self.limit = top;
            self.push(thread);
            self.enter(entry, 1, false)?;
        }
        Ok(())
    }
    fn enter(&mut self, id: usize, argc: usize, indirect: bool) -> Result<()> {
        let f = self.module.funcs.get(id).ok_or_else(fault)?;
        let base = self.sp;
        let end = base + argc * 8 + 8 + f.frame;
        if self.calls.len() >= 4096 {
            return Err(error(0, "interpreter stack exhausted"));
        }
        self.grow_stack(end)?;
        let start = self.stack.len().checked_sub(argc).ok_or_else(fault)?;
        for i in 0..argc {
            let arg = self.stack[start + i];
            self.write(base + (argc - i) * 8, K::L, arg)?;
            if i < f.params {
                self.write(end - (i + 1) * 8, K::L, arg)?;
            }
        }
        self.stack
            .truncate(start.checked_sub(usize::from(indirect)).ok_or_else(fault)?);
        let va = base + argc.saturating_sub(f.params) * 8;
        self.calls.push(Frame {
            id,
            pc: 0,
            base,
            end,
            va,
            discard: false,
        });
        Ok(())
    }
    fn execute(&mut self) -> Result<(i64, bool)> {
        loop {
            self.steps += 1;
            if self.steps > 2_000_000_000 || self.out.len() > 16 * 1024 * 1024 {
                return Err(error(0, "interpreter resource limit"));
            }
            let active = self.calls.last_mut().ok_or_else(fault)?;
            let f = *active;
            active.pc += 1;
            let op = *self.module.funcs[f.id].ops.get(f.pc).ok_or_else(fault)?;
            match op {
                Kst(x) => self.push(x),
                SquareRoot => {
                    let x = f64::from_bits(self.pop()? as u64);
                    if x < 0.0 {
                        self.fp |= 1;
                    }
                    self.push(x.sqrt().to_bits() as i64);
                }
                LeadingZeros => {
                    let x = self.pop()?;
                    self.push(i64::from(x.leading_zeros()));
                }
                Addr(n) => self.push((f.end - n) as i64),
                Global(n) => self.push(n as i64),
                Pair(kind, slot) => {
                    let y = self.pop()?;
                    let x = self.pop()?;
                    let p = f.end - slot;
                    self.write(p, kind, x)?;
                    self.write(p + kind.size(), kind, y)?;
                    self.push(p as i64);
                }
                ThreadLocal(n) => {
                    let src = self.ptr()?;
                    let p = src + (n + 8) * ((self.thread as usize & 15) + 1);
                    if self.read(p - 8, K::UL)? != self.thread {
                        let bytes = self.range(src, n)?;
                        self.range(p, n)?;
                        self.mem.copy_within(bytes, p);
                        self.write(p - 8, K::UL, self.thread)?;
                    }
                    self.push(p as i64);
                }
                Func(n) => self.push(n as i64 + 1),
                Va => self.push(f.va as i64),
                Load(k) => {
                    let p = self.ptr()?;
                    self.push(self.read(p, k)?);
                }
                Local(n, k) => self.push(self.read(f.end - n, k)?),
                Store(k) => {
                    let x = self.pop()?;
                    let p = self.ptr()?;
                    self.write(p, k, x)?;
                    self.push(k.normalize(x));
                }
                StackAlloc(slot) => {
                    let bytes = self.ptr()?;
                    let base = self.sp;
                    if bytes == 0 || bytes > 16 * 1024 * 1024 {
                        return Err(fault());
                    }
                    self.grow_stack(base + bytes.next_multiple_of(16))?;
                    self.write(f.end - slot, K::UL, base as i64)?;
                    self.write(f.end - slot + 8, K::UL, bytes as i64)?;
                }
                StackFree(slot) => {
                    let base = offset(self.read(f.end - slot, K::UL)?)?;
                    if base < f.end || base > self.sp {
                        return Err(fault());
                    }
                    self.sp = base;
                }
                ZeroVla(slot) => {
                    let p = offset(self.read(f.end - slot, K::UL)?)?;
                    let n = offset(self.read(f.end - slot + 8, K::UL)?)?;
                    let range = self.range(p, n)?;
                    self.mem[range].fill(0);
                }
                Atomic(A::Lock | A::Unlock | A::CompilerFence | A::Fence) => {}
                Atomic(A::Load(k)) => {
                    let p = self.ptr()?;
                    self.push(self.read(p, k)?);
                }
                Atomic(A::Compare(k)) => {
                    let desired = self.pop()?;
                    let expected = self.ptr()?;
                    let p = self.ptr()?;
                    let old = self.read(p, k)?;
                    let same = old == self.read(expected, k)?;
                    if same {
                        self.write(p, k, desired)?;
                    } else {
                        self.write(expected, k, old)?;
                    }
                    self.push(i64::from(same));
                }
                Atomic(a @ (A::Exchange(k) | A::Store(k) | A::FetchAdd(k, _))) => {
                    let arg = self.pop()?;
                    let p = self.ptr()?;
                    let old = self.read(p, k)?;
                    let value = if matches!(a, A::FetchAdd(..)) {
                        k.normalize(old.wrapping_add(arg))
                    } else {
                        arg
                    };
                    self.write(p, k, value)?;
                    self.push(if matches!(a, A::Exchange(_) | A::FetchAdd(_, true)) {
                        old
                    } else {
                        value
                    });
                }
                Memory(Bytes::Length) => {
                    let p = self.ptr()?;
                    let start = self.range(p, 0)?.start;
                    let n = self.mem[start..]
                        .iter()
                        .position(|&b| b == 0)
                        .ok_or_else(fault)?;
                    self.push(n as i64);
                }
                Memory(op) => {
                    let n = self.ptr()?;
                    let rhs = self.pop()?;
                    let p = self.ptr()?;
                    if n == 0 {
                        self.push(if matches!(op, Bytes::Compare | Bytes::Find) {
                            0
                        } else {
                            p as i64
                        });
                        continue;
                    }
                    let r = self.range(p, n)?;
                    let value = match op {
                        Bytes::Copy | Bytes::Move => {
                            let src = self.range(offset(rhs)?, n)?;
                            self.mem.copy_within(src, p);
                            p as i64
                        }
                        Bytes::Fill => {
                            self.mem[r].fill(rhs as u8);
                            p as i64
                        }
                        Bytes::Find => self.mem[r]
                            .iter()
                            .position(|&b| b == rhs as u8)
                            .map_or(0, |i| (i + p) as i64),
                        Bytes::Compare => {
                            let other = self.range(offset(rhs)?, n)?;
                            self.mem[r]
                                .iter()
                                .zip(&self.mem[other])
                                .find(|(x, y)| x != y)
                                .map_or(0, |(&x, &y)| i64::from(x) - i64::from(y))
                        }
                        Bytes::Length => unreachable!(),
                    };
                    self.push(value);
                }
                Clear(n) => {
                    let p = self.ptr()?;
                    let dst = self.range(p, n)?;
                    self.mem[dst].fill(0);
                }
                Copy(n) => {
                    let src = self.ptr()?;
                    let dest = self.ptr()?;
                    self.range(dest, n)?;
                    let r = self.range(src, n)?;
                    self.mem.copy_within(r, dest);
                    self.push(dest as i64);
                }
                Dup => self.push(*self.stack.last().ok_or_else(fault)?),
                Swap => {
                    let n = self.stack.len().checked_sub(2).ok_or_else(fault)?;
                    self.stack.swap(n, n + 1);
                }
                Rot => {
                    let n = self.stack.len().checked_sub(3).ok_or_else(fault)?;
                    self.stack[n..].rotate_left(1);
                }
                Pop => {
                    self.pop()?;
                }
                Offset(n) => {
                    let v = self.pop()?;
                    self.push(v.wrapping_add(n));
                }
                Cast(a, b) => {
                    let v = self.pop()?;
                    self.push(a.cast(v, b));
                }
                Update(slot, k, delta) => {
                    let p = f.end - slot;
                    let x = self.read(p, k)?;
                    self.write(p, k, x.wrapping_add(i64::from(delta)))?;
                }
                Immediate(b, k, n) => {
                    let x = self.stack.last_mut().ok_or_else(fault)?;
                    *x = b.eval(k, *x, i64::from(n)).ok_or_else(fault)?;
                }
                Bin(b, k) => {
                    let y = self.pop()?;
                    let x = self.pop()?;
                    if k.real() && b == super::ir::B::Div && k.as_double(y) == 0.0 {
                        let a = k.as_double(x);
                        if a.is_finite() {
                            self.fp |= if a == 0.0 { 1 } else { 4 };
                        }
                    }
                    self.push(
                        b.eval(k, x, y)
                            .ok_or_else(|| error(0, "arithmetic fault"))?,
                    );
                }
                Label(_) => {}
                Jz(n) | Jump(n) => {
                    if matches!(op, Jump(_)) || self.pop()? == 0 {
                        let next = self.labels[f.id][n] + 1;
                        self.calls.last_mut().ok_or_else(fault)?.pc = next;
                        if next <= f.pc
                            && self.steps >= self.next_tick
                            && let Some(entry) = self.scheduler
                            && !self.module.funcs[f.id].runtime
                        {
                            self.next_tick = self.steps + 1024;
                            self.enter(entry, 0, false)?;
                            self.calls.last_mut().ok_or_else(fault)?.discard = true;
                        }
                    }
                }
                Call(n) | Direct(_, n) => {
                    let n = n as usize;
                    let start = self.stack.len().checked_sub(n).ok_or_else(fault)?;

                    let target = if let Direct(id, _) = op {
                        id
                    } else {
                        offset(*self.stack.get(start.wrapping_sub(1)).ok_or_else(fault)?)?
                            .checked_sub(1)
                            .ok_or_else(fault)?
                    };
                    self.enter(target, n, matches!(op, Call(_)))?;
                }
                Ret | RetCopy(_) => {
                    let mut result = self.pop()?;
                    if let RetCopy(n) = op {
                        let dest = offset(self.read(f.base + 8, K::UL)?)?;
                        let src = self.range(offset(result)?, n)?;
                        self.range(dest, n)?;
                        self.mem.copy_within(src, dest);
                        result = dest as i64;
                    }
                    self.sp = f.base;
                    self.calls.pop();
                    if self.calls.is_empty() {
                        return Ok((result, false));
                    }
                    if !f.discard {
                        self.push(result);
                    }
                }
                Trap(Sys::Context) => self.switch()?,
                Trap(Sys::Exit) => return Ok((self.pop()?, true)),
                Trap(Sys::Save) => {
                    let p = self.ptr()?;
                    self.jumps.insert(
                        p,
                        Task {
                            calls: self.calls.to_vec(),
                            stack: self.stack.to_vec(),
                            sp: self.sp,
                            limit: self.limit,
                            thread: self.thread,
                            fp: self.fp,
                        },
                    );
                    self.push(0);
                }
                Trap(Sys::Restore) => {
                    let v = self.pop()?;
                    let p = self.ptr()?;
                    let t = self
                        .jumps
                        .get(&p)
                        .filter(|t| t.thread == self.thread)
                        .ok_or_else(fault)?;
                    self.sp = t.sp;
                    self.calls = t.calls.to_vec();
                    self.stack = t.stack.to_vec();
                    self.push(if v == 0 { 1 } else { v });
                }
                Trap(sys) => {
                    let v = self.trap(sys)?;
                    self.push(v);
                }
            }
        }
    }
    // Mappings live above the interpreter's stacks and use offsets, so
    // growing the backing vector never changes a C pointer. The gap is
    // reserved only on demand. Free ranges can be reused without growing.
    fn map(&mut self, bytes: usize) -> i64 {
        const LIMIT: usize = 128 * 1024 * 1024;
        if bytes == 0 || bytes > LIMIT {
            return 0;
        }
        let n = bytes.next_multiple_of(4096);
        let base = if self.map_base != 0 {
            self.map_base
        } else {
            (self.mem.len() + 8 * 1024 * 1024).next_multiple_of(4096)
        };
        let mut start = base;
        for (&addr, &len) in &self.maps {
            if start + n <= addr {
                break;
            }
            start = addr + len;
        }
        let end = start + n;
        if end > LIMIT {
            return 0;
        }
        if end > self.mem.len() {
            if self.mem.try_reserve(end - self.mem.len()).is_err() {
                return 0;
            }
            self.mem.resize(end, 0);
        }
        self.mem[start..end].fill(0);
        self.map_base = base;
        self.maps.insert(start, n);
        start as i64
    }
    fn trap(&mut self, sys: Sys) -> Result<i64> {
        match sys {
            Sys::Scheduler => {
                self.scheduler = Some(self.ptr()?.checked_sub(1).ok_or_else(fault)?);
                Ok(0)
            }
            Sys::Thread => Ok(self.thread),
            Sys::Parallel => Ok(0),
            Sys::Yield => {
                std::thread::yield_now();
                Ok(0)
            }
            Sys::Resolution => {
                let p = self.ptr()?;
                self.write(p, K::L, 0)?;
                self.write(p + 8, K::L, 1)?;
                Ok(0)
            }
            Sys::Now => {
                let p = self.ptr()?;
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_err(|_| fault())?;
                self.write(p, K::L, now.as_secs() as i64)?;
                self.write(p + 8, K::L, i64::from(now.subsec_nanos()))?;
                Ok(0)
            }
            Sys::Spawn | Sys::WaitThread | Sys::Sleep | Sys::ThreadExit => Err(fault()),
            Sys::GetFp => Ok(self.fp),
            Sys::SetFp => {
                self.fp = (self.pop()? & 0x603d) | 0x1f80;
                Ok(0)
            }
            Sys::Heap => Ok(self.heap as i64),
            Sys::HeapExtent => {
                self.pop()?;
                Ok(524288)
            }
            Sys::Map => {
                let len = self.pop()?;
                Ok(self.map(len as usize))
            }
            Sys::Unmap => {
                let len = self.ptr()?;
                let addr = self.ptr()?;
                if self.maps.remove(&addr)
                    != Some(len.checked_next_multiple_of(4096).ok_or_else(fault)?)
                {
                    return Err(fault());
                }
                if self.maps.is_empty() {
                    self.mem.truncate(self.map_base);
                }
                Ok(0)
            }
            Sys::Clock => Ok(self.started.elapsed().as_micros() as i64),
            Sys::Time => Ok(std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs() as i64)),
            Sys::Shell => {
                let p = self.ptr()?;
                if p == 0 {
                    return Ok(1);
                }
                let args = self.string(p)?;
                #[cfg(windows)]
                let mut shell = std::process::Command::new("cmd.exe");
                #[cfg(windows)]
                shell.args(["/D", "/S", "/C"]);
                #[cfg(not(windows))]
                let mut shell = std::process::Command::new("/bin/sh");
                #[cfg(not(windows))]
                shell.arg("-c");
                let result = shell
                    .arg(String::from_utf8_lossy(&args).as_ref())
                    .output()
                    .map_err(|_| fault())?;
                self.out.extend(result.stdout);
                Ok(i64::from(result.status.code().unwrap_or(1)) << 8)
            }
            Sys::Open => {
                self.pop()?;
                let flags = self.pop()?;
                let p = self.ptr()?;
                let name = self.string(p)?;
                if flags & 128 != 0 && self.files.contains_key(&name) {
                    return Ok(-17);
                }
                if flags & 64 == 0 && !self.files.contains_key(&name) {
                    return Ok(-1);
                }
                let data = self.files.entry(name.to_vec()).or_default();
                if flags & 512 != 0 {
                    data.clear();
                }
                let pos = if flags & 1024 != 0 { data.len() } else { 0 };
                let mut fd = 3;
                while self.fds.contains_key(&fd) {
                    fd += 1;
                }
                self.fds.insert(fd, (name, pos));
                Ok(fd)
            }
            Sys::Close => {
                let fd = self.pop()?;
                self.fds.remove(&fd);
                Ok(0)
            }
            Sys::Read | Sys::Write => {
                let n = self.ptr()?;
                let p = self.ptr()?;
                let fd = self.pop()?;
                let r = self.range(p, n)?;
                if matches!(sys, Sys::Write) && matches!(fd, 1 | 2) {
                    self.out.extend_from_slice(&self.mem[r]);
                    return Ok(n as i64);
                }
                if fd == 0 {
                    use std::io::Read;
                    return Ok(std::io::stdin()
                        .read(&mut self.mem[r])
                        .map_or(-1, |n| n as i64));
                }
                let Some((name, pos)) = self.fds.get_mut(&fd) else {
                    return Ok(-1);
                };
                let Some(data) = self.files.get_mut(name) else {
                    return Ok(-1);
                };
                if matches!(sys, Sys::Write) {
                    if *pos + n > 32 * 1024 * 1024 {
                        return Ok(-1);
                    }
                    data.resize(data.len().max(*pos + n), 0);
                    data[*pos..*pos + n].copy_from_slice(&self.mem[r]);
                    *pos += n;
                    Ok(n as i64)
                } else {
                    let m = n.min(data.len().saturating_sub(*pos));
                    if m > 0 {
                        self.mem[p..p + m].copy_from_slice(&data[*pos..*pos + m]);
                    }
                    *pos += m;
                    Ok(m as i64)
                }
            }
            Sys::Seek => {
                let how = self.pop()?;
                let by = self.pop()?;
                let fd = self.pop()?;
                let Some((name, pos)) = self.fds.get_mut(&fd) else {
                    return Ok(-1);
                };
                let base = match how {
                    1 => *pos,
                    2 => self.files.get(name).map_or(0, Vec::len),
                    _ => 0,
                };
                let n = (base as i64).saturating_add(by);
                if !(0..=32 * 1024 * 1024).contains(&n) {
                    return Ok(-1);
                }
                *pos = n as usize;
                Ok(n)
            }
            Sys::Delete => {
                let p = self.ptr()?;
                let n = self.string(p)?;
                Ok(if self.files.remove(&n).is_some() {
                    0
                } else {
                    -1
                })
            }
            Sys::Rename => {
                let y = self.ptr()?;
                let x = self.ptr()?;
                let (a, b) = (self.string(x)?, self.string(y)?);
                if let Some(v) = self.files.remove(&a) {
                    self.files.insert(b, v);
                    Ok(0)
                } else {
                    Ok(-1)
                }
            }
            Sys::Env => Ok(self.process[2]),
            Sys::Argv => Ok(self.process[1]),
            Sys::Argc => Ok(self.process[0]),
            _ => Ok(0),
        }
    }
}
