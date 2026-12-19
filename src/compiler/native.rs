//! Machine code selection, relocation and executable images.
use super::ir::{A, B, Bytes, Function, JumpTable, K, Module, Op::*, Sys};
use crate::{Architecture, Result, Target, error};
use alloc::{vec, vec::Vec};
mod aarch64;
mod atomic;
mod bytes;
mod compact;
mod control;
mod darwin;
mod division;
mod expression;
mod homes;
mod lanes;
mod loops;
mod mach;
#[cfg(not(target_os = "none"))]
pub mod object;
mod packed;
mod patterns;
#[cfg(not(target_os = "none"))]
mod pe;
mod registers;
mod riscv64;
mod scalar;
mod slots;
mod stack;
mod threads;
mod vector;
const BASE: usize = 0x40000000;
// ELF header and two program headers. The guest loader uses a dedicated page.
fn entry_offset(target: Target) -> usize {
    if target.is_windows() {
        return 0;
    }
    if target.is_macos() {
        return mach::HEADER;
    }
    if target.is_linux() {
        64 + 2 * 56
    } else {
        target.page()
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum CallKind {
    Stack,
    Variadic,
    Registers,
    Chain,
}
struct Encoder {
    bytes: Vec<u8>,
    // Address of bytes[0] in a fixed-address executable. Relocatable
    // units and images subject to rebasing keep relative jump tables.
    x86_fixed_base: Option<usize>,
    functions: Vec<(usize, usize)>,
    globals: Vec<(usize, usize)>,
    imports: Vec<(usize, alloc::string::String)>,
    target: Target,
    heap: usize,
    alignment: usize,
    needs_heap: bool,
    cooperative: bool,
    calls: Vec<CallKind>,
    indirect: u8,
    register_params: bool,
    incoming: usize,
    result_slot: usize,
    homes: homes::Homes,
    spare: bool,
    // Optional immutable snapshot of the process inputs. Reserve it before
    // the heap only for whole images that reclaim the startup registers.
    process: Option<usize>,
}
pub fn emit(m: &Module, target: Target) -> Result<Vec<u8>> {
    let (encoder, live) = prepare(m, target)?;
    encode(encoder, live, &m.funcs, &m.data)
}

// Linear compilation can release the IR for each function as soon as
// its relocations have been recorded. The borrow-only API stays available
// to callers that emit the same module for more than one target.
pub fn emit_owned(m: Module, target: Target) -> Result<Vec<u8>> {
    let (encoder, live) = prepare(&m, target)?;
    encode(encoder, live, m.funcs, &m.data)
}

fn prepare(m: &Module, target: Target) -> Result<(Encoder, Vec<bool>)> {
    let mut e = Encoder {
        bytes: vec![0; entry_offset(target)],
        x86_fixed_base: None,
        functions: Vec::new(),
        globals: Vec::new(),
        imports: Vec::new(),
        target,
        alignment: m.zero_align,
        heap: m.memory_size().next_multiple_of(16),
        needs_heap: false,
        cooperative: target == Target::RustLinux
            && m.funcs.iter().any(|f| f.runtime && f.name == "thrd_create"),
        calls: Vec::new(),
        indirect: 0,
        register_params: false,
        incoming: 0,
        result_slot: 0,
        homes: homes::Homes::default(),
        spare: false,
        process: None,
    };
    // A final image has no external callers. Startup, the finalizer
    // and every address taken by a live function are roots. Relocatable
    // objects still export the full set of definitions to the linker.
    let init = !matches!(m.funcs[0].ops.as_slice(), [Kst(0), Ret]);
    let mut live = vec![false; m.funcs.len()];
    let mut work = vec![m.main];
    if init {
        work.push(0);
    }
    work.extend(m.finish);
    while let Some(i) = work.pop() {
        if core::mem::replace(&mut live[i], true) {
            continue;
        }
        for op in &m.funcs[i].ops {
            if let Func(id) | Direct(id, _, _) = *op
                && !live[id]
            {
                work.push(id);
            }
        }
    }
    e.select_calls(m, &live, None);
    if matches!(target.arch, Architecture::X86_64 | Architecture::Aarch64) {
        let mut inputs = false;
        e.spare = true;
        for (f, &active) in m.funcs.iter().zip(&live) {
            if !active {
                continue;
            }
            for &op in &f.ops {
                match op {
                    Trap(Sys::Context) => e.spare = false,
                    Trap(Sys::Argc | Sys::Argv | Sys::Env | Sys::Shell) => inputs = true,
                    _ => {}
                }
            }
        }
        if e.spare && (inputs || target.arch == Architecture::X86_64) {
            e.process = Some(e.heap);
            e.heap += 32;
        }
    }
    startup(
        &mut e,
        m.funcs[m.main].params.len(),
        m.main,
        m.finish,
        usize::from(init),
    )?;
    Ok((e, live))
}

// Keep temporary code buffers bounded on small heaps. A function is
// always encoded into a single buffer, so its own branch fixups and jump
// table offsets remain local. File relocations use cumulative positions.
#[derive(Default)]
struct Chunks {
    offset: usize,
    bytes: Vec<Vec<u8>>,
    functions: Vec<(usize, usize)>,
    globals: Vec<(usize, usize)>,
}
impl Chunks {
    fn push(&mut self, e: &mut Encoder) {
        for (items, saved) in [
            (&mut e.functions, &mut self.functions),
            (&mut e.globals, &mut self.globals),
        ] {
            saved.extend(items.drain(..).map(|(at, id)| (self.offset + at, id)));
        }
        self.offset += e.bytes.len();
        e.bytes.shrink_to_fit();
        self.bytes.push(core::mem::take(&mut e.bytes));
    }
    fn join(mut self, e: &mut Encoder, data: usize) {
        self.push(e);
        e.bytes = Vec::with_capacity(self.offset.next_multiple_of(e.target.page()) + data);
        for chunk in self.bytes {
            e.bytes.extend_from_slice(&chunk);
        }
        e.functions = self.functions;
        e.globals = self.globals;
    }
}

fn encode<F: core::borrow::Borrow<Function>>(
    mut e: Encoder,
    live: Vec<bool>,
    functions: impl IntoIterator<Item = F>,
    data: &[u8],
) -> Result<Vec<u8>> {
    let mut chunks = Chunks::default();
    let mut starts = vec![0; live.len()];
    for (id, f) in functions.into_iter().enumerate() {
        if !live[id] {
            continue;
        }
        // Vec doubles when it grows. End a chunk after two pages so
        // the next small function rarely needs a contiguous 32 KiB.
        if e.target == Target::RustLinux && e.bytes.len() >= 2 * e.target.page() {
            chunks.push(&mut e);
        }
        e.x86_fixed_base = (e.target.arch == Architecture::X86_64
            && (e.target.is_linux() || e.target == Target::RustLinux))
            .then_some(BASE + chunks.offset);
        starts[id] = chunks.offset + e.bytes.len();
        e.register_params = e.uses_registers(id);
        e.function(f.borrow())?;
    }
    if chunks.offset != 0 {
        chunks.join(&mut e, data.len());
    }
    for (pos, id) in core::mem::take(&mut e.functions) {
        e.relocate(pos, starts[id])?;
    }
    image(e, data)
}
fn startup(
    e: &mut Encoder,
    n: usize,
    main: usize,
    finish: Option<usize>,
    inits: usize,
) -> Result<()> {
    if e.target.arch == Architecture::Riscv64 {
        return riscv64::startup(e, n, main, finish, inits);
    }
    if e.target.arch == Architecture::Aarch64 {
        return aarch64::startup(e, n, main, finish, inits);
    }
    #[cfg(not(target_os = "none"))]
    if e.target.is_windows() {
        return pe::startup(e, n, main, finish, inits);
    }
    if e.target.is_linux() {
        e.raw(&[
            0x4c, 0x8b, 0x24, 0x24, 0x4c, 0x8d, 0x6c, 0x24, 8, 0x4f, 0x8d, 0x74, 0xe5, 8,
        ]);
    } else {
        e.raw(&[0x49, 0x89, 0xfc, 0x49, 0x89, 0xf5, 0x49, 0x89, 0xd6]);
    }
    e.cpu_features();
    e.save_process();
    e.raw(&[0xbb, 16, 0, 0, 0]); // RBX distinguishes the main thread from worker descriptors.
    for i in 0..inits {
        e.direct(i, 0);
    }
    if n > 3 {
        return Err(error(0, "invalid main signature"));
    }
    if n >= 1 {
        e.raw(&[0x41, 0x54]);
    }
    if n >= 2 {
        e.raw(&[0x41, 0x55]);
    }
    if n >= 3 {
        e.raw(&[0x41, 0x56]);
    }
    e.direct(main, n);
    e.raw(&[0x50]);
    if let Some(f) = finish {
        e.direct(f, 0);
    }
    e.raw(&[0x5f]);
    if e.target.is_macos() {
        e.mac_call("_exit");
    } else {
        e.syscall(231, 1);
    }
    e.raw(&[0x0f, 0x0b]);
    Ok(())
}
fn image(mut e: Encoder, data: &[u8]) -> Result<Vec<u8>> {
    let target = e.target;
    #[cfg(not(target_os = "none"))]
    if target.is_windows() {
        return pe::image(e, data);
    }
    if target.is_macos() {
        return mach::image(e, data);
    }
    if !e.imports.is_empty() {
        return Err(error(0, "unexpected system import"));
    }
    let page = target.page();
    let code_len = e.bytes.len();
    // Linux maps each segment at a page-congruent offset. Share the last
    // file page, keeping RX and private RW on distinct virtual pages.
    // RustLinux's loader requires page-aligned file offsets as well.
    let (data_file, data_start) = if target.is_linux() {
        let offset = code_len.next_multiple_of(e.alignment);
        (offset, offset + page)
    } else {
        let offset = code_len.next_multiple_of(page);
        (offset, offset)
    };
    e.bytes.resize(data_file, 0);
    // Trailing zeroes belong in the segment's memory size only.
    let initialized = data.iter().rposition(|&b| b != 0).map_or(0, |n| n + 1);
    let data = &data[..initialized];
    e.bytes.extend_from_slice(data);
    for (pos, off) in core::mem::take(&mut e.globals) {
        e.relocate(pos, data_start + off)?;
    }
    let mem = e.heap
        + if e.needs_heap && target != Target::RustLinux {
            524288
        } else {
            0
        };
    if target == Target::RustLinux && data_start + mem > Target::RUSTLINUX_HEAP_END - BASE {
        return Err(error(0, "RustLinux image exceeds user memory"));
    }
    let out = &mut e.bytes;
    out[48] = target.elf_flags();
    out[..7].copy_from_slice(b"\x7fELF\x02\x01\x01");
    for (i, v) in [
        (16, 2u16),
        (18, u16::from(target.machine())),
        (52, 64),
        (54, 56),
        (56, 2),
    ] {
        out[i..i + 2].copy_from_slice(&v.to_le_bytes());
    }
    for (i, v) in [(20, 1u32), (64, 1), (68, 5), (120, 1), (124, 6)] {
        out[i..i + 4].copy_from_slice(&v.to_le_bytes());
    }
    for (i, v) in [
        (24, BASE + entry_offset(target)),
        (32, 64),
        (80, BASE),
        (88, BASE),
        (96, code_len),
        (104, code_len),
        (112, page),
        (128, data_file),
        (136, BASE + data_start),
        (144, BASE + data_start),
        (152, data.len()),
        (160, mem),
        (168, page),
    ] {
        out[i..i + 8].copy_from_slice(&(v as u64).to_le_bytes());
    }
    Ok(e.bytes)
}
// Allow a RIP-relative LEA followed by an indexed jump even if a
// fixed table does not fit in the signed displacement of a single JMP.
const X86_DISPATCH: usize = 10;
impl Encoder {
    fn reserve_table(&mut self, t: &JumpTable) -> usize {
        let at = self.bytes.len();
        // x86 short branches can still shrink before final placement.
        // Leave enough room to align pointers after that pass.
        let bytes = if self.x86_fixed_base.is_some() {
            8 * t.labels.len() + 7
        } else {
            4 * t.labels.len()
        };
        self.bytes.resize(at + bytes, 0);
        at
    }
    fn fill_tables(
        &mut self,
        tables: &[(usize, usize)],
        f: &Function,
        labels: &[usize],
    ) -> Result<()> {
        for &(base, id) in tables {
            if let Some(origin) = self.x86_fixed_base {
                let aligned = (origin + base).next_multiple_of(8);
                let start = base - X86_DISPATCH;
                if let Ok(address) = i32::try_from(aligned) {
                    // jmp qword ptr [index * 8 + disp32]
                    self.bytes[start..start + 3].copy_from_slice(&[0xff, 0x24, 0xc5]);
                    self.bytes[start + 3..start + 7].copy_from_slice(&address.to_le_bytes());
                } else {
                    // lea rcx,[rip+padding]; jmp qword ptr [rcx+rax*8]
                    let padding = (aligned - origin - base) as u8;
                    self.bytes[start..start + 3].copy_from_slice(&[0x48, 0x8d, 0x0d]);
                    self.bytes[start + 3..start + 7]
                        .copy_from_slice(&i32::from(3 + padding).to_le_bytes());
                    self.bytes[start + 7..base].copy_from_slice(&[0xff, 0x24, 0xc1]);
                }
                for (i, &label) in f.tables[id].labels.iter().enumerate() {
                    let address = (origin + labels[label]) as u64;
                    let at = aligned - origin + i * 8;
                    self.bytes[at..at + 8].copy_from_slice(&address.to_le_bytes());
                }
                continue;
            }
            // Signed table offsets survive movement of a complete
            // function in a relocatable object or a rebased image.
            for (i, &label) in f.tables[id].labels.iter().enumerate() {
                let delta = i32::try_from(labels[label] as i64 - base as i64)
                    .map_err(|_| error(0, "jump table out of range"))?;
                let at = base + i * 4;
                self.bytes[at..at + 4].copy_from_slice(&delta.to_le_bytes());
            }
        }
        Ok(())
    }
    fn raw(&mut self, b: &[u8]) {
        self.bytes.extend_from_slice(b);
    }
    fn int(&mut self, v: i32) {
        self.raw(&v.to_le_bytes());
    }
    fn hole(&mut self) -> usize {
        let n = self.bytes.len();
        self.int(0);
        n
    }
    fn patch(&mut self, n: usize, to: usize) {
        self.bytes[n..n + 4].copy_from_slice(&((to as i64 - n as i64 - 4) as i32).to_le_bytes());
    }
    fn here(&mut self, n: usize) {
        self.patch(n, self.bytes.len());
    }
    fn direct(&mut self, id: usize, n: usize) {
        if matches!(self.calls.get(id), None | Some(CallKind::Variadic)) {
            if n == 0 {
                self.raw(&[0x45, 0x31, 0xd2]);
            } else {
                self.raw(&[0x41, 0xba]);
                self.int(n as i32);
            }
        }
        self.raw(&[0xe8]);
        let at = self.hole();
        self.functions.push((at, id));
    }
    fn save_process(&mut self) {
        if let Some(base) = self.process {
            // R12..R14 hold the startup values, R15 the SIMD level.
            for i in 0..4 {
                self.raw(&[0x4c, 0x89, 0x25 | (i as u8) << 3]);
                let at = self.hole();
                self.globals.push((at, base + i * 8));
            }
        }
    }
    fn process_input(&mut self, d: u8, field: u8) {
        if let Some(base) = self.process {
            self.raw(&[0x48, 0x8b, 0x05 | d << 3]);
            let at = self.hole();
            self.globals.push((at, base + field as usize * 8));
        } else {
            self.raw(&[0x4c, 0x89, 0xe0 | field << 3 | d]);
        }
    }
    fn global(&mut self, n: usize) {
        self.raw(&[0x48, 0x8d]);
        self.rip_operand(n);
    }
    fn rip_operand(&mut self, n: usize) {
        self.raw(&[0x05]); // register zero, RIP-relative, disp32 last
        let at = self.hole();
        self.globals.push((at, n));
    }
    fn syscall(&mut self, linux: i32, guest: i32) {
        self.raw(&[0xb8]);
        if self.target.is_linux() {
            self.int(linux);
            self.raw(&[0x0f, 5]);
        } else {
            self.int(guest);
            self.raw(&[0xcd, 0x80]);
        }
    }
    fn relocate(&mut self, at: usize, dest: usize) -> Result<()> {
        if self.target.arch == Architecture::Riscv64 {
            return riscv64::patch(&mut self.bytes, at, dest);
        }
        if self.target.arch == Architecture::Aarch64 {
            return aarch64::patch(&mut self.bytes, at, dest);
        }
        if i32::try_from(dest as i64 - at as i64 - 4).is_err() {
            return Err(error(0, "x86-64 relocation out of range"));
        }
        self.patch(at, dest);
        Ok(())
    }
    fn function(&mut self, f: &Function) -> Result<()> {
        if self.target.arch == Architecture::Riscv64 {
            return riscv64::function(self, f);
        }
        if self.target.arch == Architecture::Aarch64 {
            return aarch64::function(self, f);
        }
        if self.register_params && f.runtime {
            let bytes = match f.ops.as_slice() {
                [Local(8, _), Memory(Bytes::Length), Ret] => Some(Bytes::Length),
                [Local(8, _), Local(16, _), Local(24, _), Memory(op), Ret] => Some(*op),
                _ => None,
            };
            if let Some(op) = bytes {
                self.byte_entry(op);
                return Ok(());
            }
        }
        let varargs = f.ops.iter().any(|op| matches!(op, Va));
        // Fixed-arity calls already own writable argument slots above RBP.
        // Only variadic calls need the runtime count to find those slots.
        self.incoming = if f.variadic || varargs || self.register_params {
            0
        } else {
            f.params.len() * 8
        };
        self.result_slot = usize::from(f.returns_record) * 8;
        let frame = f.frame - self.incoming + if varargs { 8 } else { 0 };
        let va = -(frame as i32);
        self.prepare_homes(f, frame);
        if !self.homes.frameless {
            self.raw(&[0x55, 0x48, 0x89, 0xe5]);
            if frame > 0 && frame <= 127 {
                self.raw(&[0x48, 0x83, 0xec, frame as u8]);
            } else if frame > 0 {
                self.raw(&[0x48, 0x81, 0xec]);
                self.int(frame as i32);
            }
        }
        self.enter_homes(f);
        if self.register_params {
            self.register_inputs(f.params.len());
        } else if self.incoming == 0 && (!f.params.is_empty() || varargs) {
            // R10 carries argc. RCX addresses the first actual argument.
            self.raw(&[0x4a, 0x8d, 0x4c, 0xd5, 8]);
            for i in 0..f.params.len() {
                self.raw(&[0x48, 0x8b, 0x01, 0x48, 0x89]);
                self.frame_offset(8 * (i + 1));
                if varargs || i + 1 < f.params.len() {
                    self.raw(&[0x48, 0x83, 0xe9, 8]);
                }
            }
            if varargs {
                self.raw(&[0x48, 0x89, 0x8d]);
                self.int(va);
            }
        }
        let mut dest = vec![0; f.labels];
        let mut tables = Vec::new();
        let mut branches = Vec::new();
        let tail_calls = f.reusable_frame();
        let mut top_in_rax = false;
        let mut pc = 0;
        let mut destination = None;
        while pc < f.ops.len() {
            let op = f.ops[pc];
            if let Some((pos, slot, k)) = destination
                && pos == pc
            {
                self.store_to(slot, k, top_in_rax);
                pc += 2;
                destination = None;
                top_in_rax = false;
                continue;
            }
            if matches!(op, Offset(_) | Immediate(B::Add | B::Sub, K::UL | K::L, _))
                && self.displaced_load(&f.ops[pc..], top_in_rax)
            {
                pc += 2;
                top_in_rax = true;
                continue;
            }
            if let Cast(a, b) = op
                && Self::trivial_cast(a, b)
            {
                pc += 1;
                continue;
            }
            if matches!(op, Local(..) | Kst(_))
                && let Some((n, has_value)) =
                    self.binary_operand(&f.ops[pc..], top_in_rax, &mut branches)
            {
                pc += n;
                top_in_rax = has_value;
                continue;
            }
            if let Local(slot, K::L | K::UL | K::D) = op
                && self.homes.get(slot).is_none()
                && let [_, next, ..] = &f.ops[pc..]
                && (matches!(next, Direct(..) | Call(..) | Jump(_) | Label(_)))
            {
                // PUSH qword ptr [rbp + disp] when the next instruction
                // requires an actual stack operand instead of RAX.
                self.raw(&[0xff]);
                self.frame_operand(slot, 6);
                pc += 1;
                top_in_rax = false;
                continue;
            }
            if matches!(op, Addr(_) | Global(_)) && destination.is_none() {
                if self.constant_store(&f.ops[pc..]) {
                    pc += 4;
                    top_in_rax = false;
                    continue;
                }
                if let Some((offset, k)) = Self::local_destination(&f.ops[pc + 1..]) {
                    destination = Some((pc + 1 + offset, op, k));
                    pc += 1;
                    top_in_rax = false;
                    continue;
                }
            }
            if matches!(op, Local(..) | Bin(..) | Kst(0))
                && let Some(n) = self.compare_jump(&f.ops[pc..], &mut branches)
            {
                pc += n;
                top_in_rax = false;
                continue;
            }
            if !f.volatile
                && matches!(op, Label(_))
                && let Some(count) = self
                    .indexed_loop(&f.ops[pc..])
                    .or_else(|| self.counted_loop(&f.ops[pc..]))
            {
                pc += count;
                top_in_rax = false;
                continue;
            }
            let end = destination.map_or(f.ops.len(), |(stop, _, _)| stop);
            if let Some((n, top)) =
                self.expression(&f.ops[pc..end], pc, top_in_rax, tail_calls, &mut branches)
            {
                pc += n;
                top_in_rax = top;
                continue;
            }
            pc += 1;
            // Eliminate adjacent push/pop pairs without moving values across
            // labels or other control-flow boundaries.
            let cached = top_in_rax
                && matches!(
                    op,
                    Load(_)
                        | ReadBytes(..)
                        | Store(_)
                        | Pop
                        | Immediate(..)
                        | Offset(_)
                        | Cast(..)
                        | Jz(_)
                        | Dispatch(_)
                        | Ret
                );
            if cached {
                self.bytes.pop();
            }
            top_in_rax = matches!(
                op,
                Load(_)
                    | ReadBytes(..)
                    | Store(_)
                    | Cast(..)
                    | Offset(_)
                    | Bin(..)
                    | Immediate(..)
                    | Call(..)
            );
            if !cached
                && matches!(
                    op,
                    Load(_)
                        | ReadBytes(..)
                        | Store(_)
                        | Pop
                        | Immediate(..)
                        | Offset(_)
                        | Cast(..)
                        | Jz(_)
                        | Dispatch(_)
                        | Ret
                )
            {
                self.raw(&[0x58]);
            }
            match op {
                Volatile => {}
                StoreAt(k, disp) => self.store_displaced(k, disp),
                WriteBytes(k, big) => {
                    self.raw(&[0x58, 0x59]);
                    if big {
                        self.reverse_bytes(k, 0);
                    }
                    self.raw(match k {
                        K::U16 => &[0x66, 0x89, 1],
                        K::U => &[0x89, 1],
                        K::UL => &[0x48, 0x89, 1],
                        _ => unreachable!(),
                    });
                }
                Save(n, k) => self.store_to(Addr(n), k, false),
                Select(b, k) => {
                    self.raw(&[0x59, 0x58]);
                    self.select_pair(0, 1, b, k);
                    self.raw(&[0x50]);
                }
                Atomic(a) => self.atomic(a),
                Pair(kind, slot) => {
                    // The top of the expression stack is [imaginary,real].
                    // Swap lanes and store the object in [real,imaginary] order.
                    self.raw(&[0x48, 0x8d]);
                    self.frame_offset(slot);
                    if kind == K::F {
                        self.raw(&[0x59, 0x5a, 0x89, 0x10, 0x89, 0x48, 4]);
                    } else {
                        self.raw(&[
                            0x66, 0x0f, 0x10, 0x04, 0x24, 0x66, 0x0f, 0xc6, 0xc0, 1, 0x48, 0x83,
                            0xc4, 16, 0x66, 0x0f, 0x11, 0,
                        ]);
                    }
                    self.raw(&[0x50]);
                }
                ThreadLocal => self.thread_local(),
                Memory(op) => self.byte_operation(op),
                SquareRoot => {
                    self.raw(&[0xf2, 0x0f, 0x51, 0x04, 0x24, 0xf2, 0x0f, 0x11, 0x04, 0x24])
                }
                LeadingZeros => {
                    // BSR is part of baseline x86-64. Its zero operand
                    // leaves the result undefined, so handle that separately.
                    self.raw(&[
                        0x58, 0x48, 0x0f, 0xbd, 0xc0, 0x75, 7, 0xb8, 64, 0, 0, 0, 0xeb, 3, 0x83,
                        0xf0, 63, 0x50,
                    ]);
                }
                Kst(_) | Addr(_) | Local(..) | Func(_) | Global(_) | Direct(..) | Update(..) => {
                    unreachable!("handled in x86 expression lowering")
                }
                Va => {
                    self.raw(&[0xff, 0xb5]);
                    self.int(va);
                }
                Load(k) | ReadBytes(k, _) => {
                    self.load(k, None);
                    if matches!(op, ReadBytes(_, true)) {
                        self.reverse_bytes(k, 0);
                    }
                    self.raw(&[0x50]);
                }
                Store(k) => {
                    self.raw(&[0x59]);
                    self.raw(match k {
                        K::I8 | K::U8 => &[0x88, 1],
                        K::I16 | K::U16 => &[0x66, 0x89, 1],
                        K::I | K::U | K::F => &[0x89, 1],
                        _ => &[0x48, 0x89, 1],
                    });
                    self.raw(&[0x50]);
                }
                StackAlloc(slot) => {
                    // Spill byte count, round to 16 bytes and remember the base.
                    self.raw(&[0x58, 0x48, 0x89, 0x85]);
                    self.int(8 + self.displacement(slot));
                    self.raw(&[
                        0x48, 0x83, 0xc0, 15, 0x48, 0x83, 0xe0, 0xf0, 0x48, 0x29, 0xc4, 0x48, 0x89,
                        0xa5,
                    ]);
                    self.int(self.displacement(slot));
                }
                StackFree(slot) => {
                    // The saved base plus the rounded length is the exact
                    // incoming stack pointer even with an unaligned frame.
                    self.raw(&[0x48, 0x8b, 0x85]);
                    self.int(8 + self.displacement(slot));
                    self.raw(&[
                        0x48, 0x83, 0xc0, 15, 0x48, 0x83, 0xe0, 0xf0, 0x48, 0x03, 0x85,
                    ]);
                    self.int(self.displacement(slot));
                    self.raw(&[0x48, 0x89, 0xc4]);
                }
                ZeroVla(slot) => {
                    self.raw(&[0x48, 0x8b, 0xbd]);
                    self.int(self.displacement(slot));
                    self.raw(&[0x48, 0x8b, 0x8d]);
                    self.int(8 + self.displacement(slot));
                    self.raw(&[0x31, 0xc0, 0xf3, 0xaa]);
                }
                Clear(n) => {
                    self.raw(&[0x5f, 0x31, 0xc0, 0xb9]);
                    self.int(n as i32);
                    self.raw(&[0xf3, 0xaa]);
                }
                Copy(n @ 4..=96) => self.fixed_move(n),
                Copy(n) | RetCopy(n) => {
                    self.raw(&[0x5e]);
                    if matches!(op, Copy(_)) {
                        self.raw(&[0x5f]);
                    } else {
                        self.raw(&[0x48, 0x8b, 0x7d, 16]);
                    }
                    self.raw(&[0x48, 0x89, 0xf8, 0xb9]);
                    self.int(n as i32);
                    self.raw(&[0xf3, 0xa4]);
                    if matches!(op, Copy(_)) {
                        self.raw(&[0x50]);
                    } else {
                        self.raw(&[0xc9, 0xc3]);
                    }
                }
                Pop => {}
                Dup => self.raw(&[0xff, 0x34, 0x24]),
                Swap => self.raw(&[0x58, 0x59, 0x50, 0x51]),
                Rot => self.raw(&[0x58, 0x59, 0x5a, 0x51, 0x50, 0x52]),
                Offset(n) => {
                    self.raw(&[0x48, 5]);
                    self.int(n as i32);
                    self.raw(&[0x50]);
                }
                Cast(a, b) => {
                    if a.real() && b.real() {
                        self.load_xmm(a);
                        if a != b {
                            self.raw(&[if a == K::F { 0xf3 } else { 0xf2 }, 0x0f, 0x5a, 0xc0]);
                        }
                        self.xmm_bits(b);
                    } else if a.real() {
                        self.load_xmm(a);
                        if b == K::UL {
                            if a == K::F {
                                self.raw(&[0xf3, 0x0f, 0x5a, 0xc0]);
                            }
                            // Above 2^63, subtract that exact power before cvttsd2si.
                            self.raw(&[0x48, 0xb9]);
                            self.raw(&9223372036854775808f64.to_le_bytes());
                            self.raw(&[
                                0x66, 0x48, 0x0f, 0x6e, 0xc9, 0x66, 0x0f, 0x2e, 0xc1, 0x0f, 0x82,
                            ]);
                            let low = self.hole();
                            self.raw(&[
                                0xf2, 0x0f, 0x5c, 0xc1, 0xf2, 0x48, 0x0f, 0x2c, 0xc0, 0x48, 0x0f,
                                0xba, 0xe8, 63, 0xe9,
                            ]);
                            let end = self.hole();
                            self.here(low);
                            self.raw(&[0xf2, 0x48, 0x0f, 0x2c, 0xc0]);
                            self.here(end);
                        } else {
                            self.raw(&[
                                if a == K::F { 0xf3 } else { 0xf2 },
                                0x48,
                                0x0f,
                                0x2c,
                                0xc0,
                            ]);
                        }
                        self.normalize(b);
                    } else if b.real() {
                        let prefix = if b == K::F { 0xf3 } else { 0xf2 };
                        if a == K::UL {
                            // Shift with a sticky low bit to preserve rounding.
                            self.raw(&[0x48, 0x85, 0xc0, 0x0f, 0x89]);
                            let low = self.hole();
                            self.raw(&[
                                0x48, 0x89, 0xc1, 0x83, 0xe1, 1, 0x48, 0xd1, 0xe8, 0x48, 0x09,
                                0xc8, prefix, 0x48, 0x0f, 0x2a, 0xc0, prefix, 0x0f, 0x58, 0xc0,
                                0xe9,
                            ]);
                            let end = self.hole();
                            self.here(low);
                            self.raw(&[prefix, 0x48, 0x0f, 0x2a, 0xc0]);
                            self.here(end);
                        } else {
                            self.raw(&[prefix, 0x48, 0x0f, 0x2a, 0xc0]);
                        }
                        self.xmm_bits(b);
                    } else {
                        self.normalize(b);
                    }
                    self.raw(&[0x50]);
                }
                Immediate(b, k, n) => {
                    if k.size() != 4 {
                        self.raw(&[0x48]);
                    }
                    match b {
                        B::Mul if i8::try_from(n).is_ok() => self.raw(&[0x6b, 0xc0, n as u8]),
                        B::Mul => {
                            self.raw(&[0x69, 0xc0]);
                            self.int(n);
                        }
                        B::Shl | B::Shr => self.raw(&[
                            0xc1,
                            if b == B::Shl {
                                0xe0
                            } else if k.unsigned() {
                                0xe8
                            } else {
                                0xf8
                            },
                            n as u8,
                        ]),
                        _ => {
                            let code = match b {
                                B::Add => 0,
                                B::Or => 1,
                                B::And => 4,
                                B::Sub => 5,
                                B::Xor => 6,
                                _ => return Err(error(0, "invalid immediate")),
                            };
                            if let Ok(x) = i8::try_from(n) {
                                self.raw(&[0x83, 0xc0 | (code << 3), x as u8]);
                            } else {
                                self.raw(&[5 | (code << 3)]);
                                self.int(n);
                            }
                        }
                    }
                    if k != K::U {
                        self.normalize(k);
                    }
                    self.raw(&[0x50]);
                }
                Bin(b, k) => self.binary(b, k)?,
                Dispatch(id) => {
                    let t = &f.tables[id];
                    if t.low != 0 {
                        if let Ok(n) = i32::try_from(t.low) {
                            self.raw(&[0x48, 0x2d]);
                            self.int(n);
                        } else {
                            self.raw(&[0x48, 0xb9]);
                            self.raw(&t.low.to_le_bytes());
                            self.raw(&[0x48, 0x29, 0xc8]);
                        }
                    }
                    if !t.covered {
                        self.raw(&[0x48, 0x3d]);
                        self.int(
                            i32::try_from(t.labels.len())
                                .map_err(|_| error(0, "jump table too large"))?,
                        );
                        self.raw(&[0x0f, 0x83]); // jae fallback
                        branches.push((self.hole(), t.fallback));
                    }
                    if self.x86_fixed_base.is_some() {
                        self.raw(&[0; X86_DISPATCH]);
                    } else {
                        self.raw(&[
                            0x48, 0x8d, 0x0d, 9, 0, 0, 0, // lea rcx,[rip+9]
                            0x48, 0x63, 0x04, 0x81, // movsxd rax,[rcx+rax*4]
                            0x48, 0x01, 0xc8, 0xff, 0xe0,
                        ]); // add rax,rcx; jmp rax
                    }
                    tables.push((self.reserve_table(t), id));
                }
                Jump(n) | Jz(n) => {
                    if matches!(op, Jz(_)) {
                        self.raw(&[0x48, 0x85, 0xc0, 0x0f, 0x84]);
                    } else {
                        if !self.cooperative {
                            self.lane_prefix(f, pc - 1);
                        }
                        if self.cooperative && !f.runtime && dest[n] != 0 {
                            self.schedule_point();
                        }
                        self.raw(&[0xe9]);
                    }
                    branches.push((self.hole(), n));
                }
                Label(n) => dest[n] = self.bytes.len(),
                Call(n, ..) => {
                    self.protect_call(pc - 1, false);
                    self.raw(&[0x41, 0xba]);
                    self.int(n as i32);
                    if n < 16 {
                        self.raw(&[0xff, 0x54, 0x24, (n * 8) as u8]);
                    } else {
                        self.raw(&[0xff, 0x94, 0x24]);
                        self.int(n as i32 * 8);
                    }
                    self.protect_call(pc - 1, true);
                    self.pop_args(n + 1);
                    self.raw(&[0x50]);
                }
                Ret => self.xreturn(),
                Trap(s) => self.trap(s),
            }
        }
        self.patch_branches(&branches, &mut dest, &mut tables);
        self.fill_tables(&tables, f, &dest)
    }
    fn pop_args(&mut self, n: u32) {
        match n {
            0 => {}
            1 => self.raw(&[0x59]),
            2..=15 => self.raw(&[0x48, 0x83, 0xc4, (n * 8) as u8]),
            _ => {
                self.raw(&[0x48, 0x81, 0xc4]);
                self.int(n as i32 * 8);
            }
        }
    }
    fn displacement(&self, slot: usize) -> i32 {
        if slot != 0 && slot <= self.incoming {
            (16 + self.result_slot + self.incoming - slot) as i32
        } else {
            self.incoming as i32 - slot as i32
        }
    }
    // ModR/M with destination RAX (or XMM0), using an RBP-relative
    // operand. Most frame accesses fit in a signed byte displacement.
    fn frame_offset(&mut self, slot: usize) {
        let displacement = self.displacement(slot);
        if let Ok(d) = i8::try_from(displacement) {
            self.raw(&[0x45, d as u8]);
        } else {
            self.raw(&[0x85]);
            self.int(displacement);
        }
    }
    fn load_opcode(&mut self, k: K) {
        use K::*;
        self.raw(match k {
            I8 => &[0x48, 0x0f, 0xbe],
            U8 => &[0x0f, 0xb6],
            I16 => &[0x48, 0x0f, 0xbf],
            U16 => &[0x0f, 0xb7],
            I => &[0x48, 0x63],
            U | F => &[0x8b],
            _ => &[0x48, 0x8b],
        });
    }
    fn load(&mut self, k: K, slot: Option<usize>) {
        self.load_opcode(k);
        if let Some(n) = slot {
            self.frame_offset(n);
        } else {
            self.raw(&[0]);
        }
    }
    fn load_xmm(&mut self, k: K) {
        self.raw(if k == K::F {
            &[0x66, 0x0f, 0x6e, 0xc0]
        } else {
            &[0x66, 0x48, 0x0f, 0x6e, 0xc0]
        });
    }
    fn xmm_bits(&mut self, k: K) {
        self.raw(if k == K::F {
            &[0x66, 0x0f, 0x7e, 0xc0]
        } else {
            &[0x66, 0x48, 0x0f, 0x7e, 0xc0]
        });
    }
    fn normalize(&mut self, k: K) {
        use K::*;
        self.raw(match k {
            I8 => &[0x48, 0x0f, 0xbe, 0xc0],
            U8 => &[0x0f, 0xb6, 0xc0],
            I16 => &[0x48, 0x0f, 0xbf, 0xc0],
            U16 => &[0x0f, 0xb7, 0xc0],
            I => &[0x48, 0x98],
            U | F => &[0x89, 0xc0],
            _ => &[],
        });
    }
    fn binary(&mut self, b: B, k: K) -> Result<()> {
        use B::*;
        self.raw(&[0x59, 0x58]);
        if k.real() {
            self.load_xmm(k);
            self.raw(if k == K::F {
                &[0x66, 0x0f, 0x6e, 0xc9]
            } else {
                &[0x66, 0x48, 0x0f, 0x6e, 0xc9]
            });
        }
        if b.comparison() {
            let u = k.unsigned() || k.real();
            if k.real() {
                if k == K::D {
                    self.raw(&[0x66]);
                }
                self.raw(&[0x0f, 0x2e, 0xc1]);
            } else {
                self.raw(&[0x48, 0x39, 0xc8]);
            }
            let cc = match b {
                Eq => 0x94,
                Ne => 0x95,
                Lt if u => 0x92,
                Le if u => 0x96,
                Gt if u => 0x97,
                Ge if u => 0x93,
                Lt => 0x9c,
                Le => 0x9e,
                Gt => 0x9f,
                _ => 0x9d,
            };
            self.raw(&[0x0f, cc, 0xc0]);
            if k.real() {
                if b == Ne {
                    self.raw(&[0x0f, 0x9a, 0xc1, 0x08, 0xc8]);
                } else {
                    self.raw(&[0x0f, 0x9b, 0xc1, 0x20, 0xc8]);
                }
            }
            self.raw(&[0x0f, 0xb6, 0xc0]);
        } else if k.real() {
            let op = match b {
                Add => 0x58,
                Sub => 0x5c,
                Mul => 0x59,
                Div => 0x5e,
                _ => return Err(error(0, "invalid float operator")),
            };
            self.raw(&[if k == K::F { 0xf3 } else { 0xf2 }, 0x0f, op, 0xc1]);
            self.xmm_bits(k);
        } else {
            self.raw(match b {
                Add => &[0x48, 1, 0xc8],
                Sub => &[0x48, 0x29, 0xc8],
                Mul => &[0x48, 0x0f, 0xaf, 0xc1],
                MulHigh => &[0x48, 0xf7, 0xe1, 0x48, 0x89, 0xd0],
                Div | Rem if k.unsigned() => &[0x31, 0xd2, 0x48, 0xf7, 0xf1],
                Div | Rem => &[0x48, 0x99, 0x48, 0xf7, 0xf9],
                And => &[0x48, 0x21, 0xc8],
                Or => &[0x48, 9, 0xc8],
                Xor => &[0x48, 0x31, 0xc8],
                Shl => &[0x48, 0xd3, 0xe0],
                Shr if k.unsigned() => &[0x48, 0xd3, 0xe8],
                Shr => &[0x48, 0xd3, 0xf8],
                _ => return Err(error(0, "invalid operator")),
            });
            if b == Rem {
                self.raw(&[0x48, 0x89, 0xd0]);
            }
            self.normalize(k);
        }
        self.raw(&[0x50]);
        Ok(())
    }
    fn trap(&mut self, s: Sys) {
        use Sys::*;
        #[cfg(not(target_os = "none"))]
        if self.target.is_windows() && self.windows_trap(s) {
            self.raw(&[0x50]);
            return;
        }
        if self.target.is_macos() && self.darwin_trap(s) {
            self.raw(&[0x50]);
            return;
        }
        match s {
            Thread | Parallel | Spawn | ThreadExit | Yield | Context | WaitThread | Now
            | Resolution | Sleep | Scheduler => self.thread_op(s),
            HeapExtent => {
                self.raw(&[0x5f]); // RDI = start of free space above globals
                if self.target == Target::RustLinux {
                    self.raw(&[0x57, 0xbf]);
                    self.int(Target::RUSTLINUX_HEAP_END as i32);
                    self.syscall(0, 45); // brk reserves up to the stack guard
                    self.raw(&[0x59, 0x48, 0x29, 0xc8, 0x79, 2, 0x31, 0xc0]); // max(brk - start, 0)
                } else {
                    self.raw(&[0xb8]);
                    self.int(524288);
                }
            }
            Heap => {
                self.needs_heap = true;
                self.global(self.heap);
            }
            Map => {
                self.raw(&[0x5e]); // RSI = length
                if self.target.is_linux() {
                    // mmap(NULL, length, PROT_READ|PROT_WRITE,
                    //      MAP_PRIVATE|MAP_ANONYMOUS, -1, 0)
                    self.raw(&[
                        0x31, 0xff, 0xba, 3, 0, 0, 0, 0x41, 0xba, 0x22, 0, 0, 0, 0x49, 0xc7, 0xc0,
                        0xff, 0xff, 0xff, 0xff, 0x45, 0x31, 0xc9,
                    ]);
                    self.syscall(9, 0);
                    self.raw(&[0x48, 0x85, 0xc0, 0x79, 2, 0x31, 0xc0]);
                } else {
                    self.raw(&[0x31, 0xc0]);
                }
            }
            Unmap => {
                self.raw(&[0x5e, 0x5f]);
                if self.target.is_linux() {
                    self.syscall(11, 0);
                } else {
                    self.raw(&[0x31, 0xc0]);
                }
            }
            // stmxcsr / ldmxcsr. Mask all traps and reserved bits even
            // when the input came from an arbitrary user-provided fenv_t.
            GetFp => self.raw(&[0x6a, 0, 0x0f, 0xae, 0x1c, 0x24, 0x58]),
            SetFp => self.raw(&[
                0x58, 0x25, 0x3d, 0x60, 0, 0, 0x0d, 0x80, 0x1f, 0, 0, 0x50, 0x0f, 0xae, 0x14, 0x24,
                0x58, 0x31, 0xc0,
            ]),
            Argc => self.process_input(0, 0),
            Argv => self.process_input(0, 1),
            Save => {
                self.raw(&[0x5f, 0x48, 0x89, 0x27, 0x48, 0x89, 0x6f, 8, 0x48, 0x8d, 5]);
                let at = self.hole();
                self.raw(&[0x48, 0x89, 0x47, 16, 0x31, 0xc0]);
                if self.spare {
                    self.raw(&[
                        0x4c, 0x89, 0x67, 24, 0x4c, 0x89, 0x6f, 32, 0x4c, 0x89, 0x77, 40, 0x4c,
                        0x89, 0x7f, 48,
                    ]);
                }
                self.here(at);
            }
            Restore => {
                self.raw(&[0x58, 0x5f]);
                if self.spare {
                    self.raw(&[
                        0x4c, 0x8b, 0x67, 24, 0x4c, 0x8b, 0x6f, 32, 0x4c, 0x8b, 0x77, 40, 0x4c,
                        0x8b, 0x7f, 48,
                    ]);
                }
                self.raw(&[
                    0x48, 0x85, 0xc0, 0x75, 2, 0xff, 0xc0, 0x48, 0x8b, 0x27, 0x48, 0x8b, 0x6f, 8,
                    0xff, 0x67, 16,
                ]);
            }
            Env => self.process_input(0, 2),
            Clock => {
                self.raw(&[0x48, 0x83, 0xec, 16]);
                if self.target.is_linux() {
                    // CLOCK_PROCESS_CPUTIME_ID, then seconds * 1e6 + ns / 1000.
                    self.raw(&[0xbf, 2, 0, 0, 0, 0x48, 0x89, 0xe6]);
                    self.syscall(228, 0);
                    self.raw(&[
                        0x59, 0x58, 0x48, 0x69, 0xc9, 0x40, 0x42, 0x0f, 0, 0x31, 0xd2, 0xbf, 0xe8,
                        3, 0, 0, 0x48, 0xf7, 0xf7, 0x48, 1, 0xc8,
                    ]);
                } else {
                    self.raw(&[0x48, 0x89, 0xe7]);
                    self.syscall(0, 43);
                    self.raw(&[
                        0x8b, 4, 0x24, 3, 0x44, 0x24, 4, 0x48, 0x83, 0xc4, 16, 0x48, 0x69, 0xc0,
                        0x10, 0x27, 0, 0,
                    ]);
                }
            }
            Time => {
                self.raw(&[0x31, 0xff]);
                self.syscall(201, 13);
            }
            Shell => self.shell(),
            Terminal => {
                self.raw(&[0x5a, 0x5f, 0xbe, 1, 0x54, 0, 0]); // ioctl(fd, TCGETS, scratch)
                self.syscall(16, 54);
            }
            Read | Write | Open | Seek => {
                self.raw(&[0x5a, 0x5e, 0x5f]);
                match s {
                    Read => self.syscall(0, 3),
                    Write => self.syscall(1, 4),
                    Open => self.syscall(2, 5),
                    _ => self.syscall(8, 19),
                }
            }
            Rename => {
                self.raw(&[0x5e, 0x5f]);
                self.syscall(82, 38);
            }
            Close | Delete | Exit => {
                self.raw(&[0x5f]);
                match s {
                    Close => self.syscall(3, 6),
                    Delete => self.syscall(87, 10),
                    _ => self.syscall(231, 1),
                }
            }
        }
        self.raw(&[0x50]);
    }
    fn shell(&mut self) {
        self.raw(&[0x5f, 0x48, 0x85, 0xff, 0x0f, 0x84]);
        let null = self.hole();
        self.syscall(57, 2);
        self.raw(&[0x48, 0x85, 0xc0, 0x0f, 0x85]);
        let parent = self.hole();
        self.raw(&[0x6a, 0, 0x57, 0x48, 0x8d, 5]);
        let opt = self.hole();
        self.raw(&[0x50, 0x48, 0x8d, 0x3d]);
        let sh = self.hole();
        // execve("/bin/sh", argv, envp).
        self.raw(&[0x57, 0x48, 0x89, 0xe6]);
        self.process_input(2, 2);
        self.syscall(59, 11);
        self.raw(&[0xbf, 127, 0, 0, 0]);
        self.syscall(60, 1);
        self.here(opt);
        self.raw(b"-c\0");
        self.here(sh);
        self.raw(b"/bin/sh\0");
        self.here(parent);
        self.raw(&[0x48, 0x85, 0xc0, 0x0f, 0x88]);
        let fail = self.hole();
        self.raw(&[
            0x48, 0x89, 0xc7, 0x6a, 0, 0x48, 0x89, 0xe6, 0x31, 0xd2, 0x45, 0x31, 0xd2,
        ]);
        self.syscall(61, 7);
        self.raw(&[0x58, 0xe9]);
        let done = self.hole();
        self.here(null);
        self.raw(&[0xb8, 1, 0, 0, 0]);
        self.here(done);
        self.here(fail);
    }
}
