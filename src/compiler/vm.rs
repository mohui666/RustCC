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
}
struct Vm<'a> {
    module: &'a Module,
    labels: Vec<Vec<usize>>,
    mem: Vec<u8>,
    stack: Vec<i64>,
    calls: Vec<Frame>,
    out: Vec<u8>,
    heap: usize,
    fds: BTreeMap<i64, (Vec<u8>, usize)>,
    files: BTreeMap<Vec<u8>, Vec<u8>>,
    jumps: BTreeMap<usize, (Vec<Frame>, Vec<i64>)>,
    process: [i64; 3],
    steps: u64,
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
    mem.resize(heap + 2 * 1024 * 1024, 0);
    let mut vm = Vm {
        module: m,
        process,
        labels,
        mem,
        stack: Vec::new(),
        calls: Vec::new(),
        heap,
        out: Vec::new(),
        fds: BTreeMap::new(),
        files: BTreeMap::new(),
        jumps: BTreeMap::new(),
        steps: 0,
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
        Ok(if k == K::F {
            (f32::from_bits(x as u32) as f64).to_bits() as i64
        } else {
            k.normalize(x)
        })
    }
    fn write(&mut self, p: usize, k: K, x: i64) -> Result<()> {
        let dst = self.range(p, k.size())?;
        let v = if k == K::F {
            (f64::from_bits(x as u64) as f32).to_bits() as i64
        } else {
            x
        };
        self.mem[dst].copy_from_slice(&v.to_le_bytes()[..k.size()]);
        Ok(())
    }
    fn string(&self, p: usize) -> Result<Vec<u8>> {
        let bytes = self.mem.get(p..).ok_or_else(fault)?;
        let end = bytes.iter().position(|&x| x == 0).ok_or_else(fault)?;
        Ok(bytes[..end].to_vec())
    }
    fn enter(&mut self, id: usize, argc: usize, indirect: bool) -> Result<()> {
        let f = self.module.funcs.get(id).ok_or_else(fault)?;
        let base = self.mem.len();
        let end = base + argc * 8 + 8 + f.frame;
        if self.calls.len() >= 4096 || end > 128 * 1024 * 1024 {
            return Err(error(0, "interpreter stack exhausted"));
        }
        self.mem.resize(end, 0);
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
                LeadingZeros => {
                    let x = self.pop()?;
                    self.push(i64::from(x.leading_zeros()));
                }
                Addr(n) => self.push((f.end - n) as i64),
                Global(n) => self.push(n as i64),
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
                    let base = self.mem.len();
                    if bytes == 0 || bytes > 16 * 1024 * 1024 || base + bytes > 128 * 1024 * 1024 {
                        return Err(fault());
                    }
                    self.mem.resize(base + bytes.next_multiple_of(16), 0);
                    self.write(f.end - slot, K::UL, base as i64)?;
                    self.write(f.end - slot + 8, K::UL, bytes as i64)?;
                }
                StackFree(slot) => {
                    let base = offset(self.read(f.end - slot, K::UL)?)?;
                    if base < f.end || base > self.mem.len() {
                        return Err(fault());
                    }
                    self.mem.truncate(base);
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
                    let raw = if k == K::F { K::U } else { k };
                    let old = self.read(p, raw)?;
                    let same = old == self.read(expected, raw)?;
                    if same {
                        self.write(p, k, desired)?;
                    } else {
                        self.write(expected, raw, old)?;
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
                    if k.real() && b == super::ir::B::Div && f64::from_bits(y as u64) == 0.0 {
                        let a = f64::from_bits(x as u64);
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
                        self.calls.last_mut().ok_or_else(fault)?.pc = self.labels[f.id][n] + 1;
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
                    self.mem.truncate(f.base);
                    self.calls.pop();
                    if self.calls.is_empty() {
                        return Ok((result, false));
                    }
                    self.push(result);
                }
                Trap(Sys::Exit) => return Ok((self.pop()?, true)),
                Trap(Sys::Save) => {
                    let p = self.ptr()?;
                    self.jumps
                        .insert(p, (self.calls.to_vec(), self.stack.to_vec()));
                    self.push(0);
                }
                Trap(Sys::Restore) => {
                    let v = self.pop()?;
                    let p = self.ptr()?;
                    let (calls, stack) = self.jumps.get(&p).ok_or_else(fault)?;
                    let end = calls.last().ok_or_else(fault)?.end;
                    self.mem.truncate(end);
                    self.calls = calls.to_vec();
                    self.stack = stack.to_vec();
                    self.push(if v == 0 { 1 } else { v });
                }
                Trap(sys) => {
                    let v = self.trap(sys)?;
                    self.push(v);
                }
            }
        }
    }
    fn trap(&mut self, sys: Sys) -> Result<i64> {
        match sys {
            Sys::GetFp => Ok(self.fp),
            Sys::SetFp => {
                self.fp = (self.pop()? & 0x603d) | 0x1f80;
                Ok(0)
            }
            Sys::Heap => Ok(self.heap as i64),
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
                let result = std::process::Command::new("/bin/sh")
                    .arg("-c")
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
