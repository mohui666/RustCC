//! RustCC relocatable objects. Each architecture owns its relocation kinds.
//! Code uses our stack ABI. The .rcc section identifies the ABI, system
//! call target and main signature, so we never silently mix incompatible code.
use super::{Architecture, Encoder, aarch64, entry_offset, image, riscv64, startup};
use crate::{
    Result, Target,
    compiler::{
        library,
        parser::{Compiler, MAX_ALIGN},
        pp::{self, Word},
    },
    error,
};
use alloc::{
    collections::{BTreeMap, BTreeSet},
    format,
    string::String,
    vec,
    vec::Vec,
};
use core::fmt::Write;
mod coff;
mod macho;

// TLS uses a registered per-thread block and a three-word header.
const ABI_TAG: &[u8; 4] = b"RCC6";

#[derive(Default)]
pub(crate) struct Linkage {
    pub functions: BTreeSet<usize>,
    pub objects: BTreeMap<usize, (String, bool, usize)>,
}
#[derive(Default)]
struct Symbol {
    name: String,
    section: u8,
    value: usize,
    size: usize,
    public: bool,
    code: bool,
}
#[derive(Default)]
struct Object {
    bss: usize,
    alignment: usize,
    text: Vec<u8>,
    data: Vec<u8>,
    symbols: Vec<Symbol>,
    refs: Vec<(usize, usize)>,
    argc: usize,
}
fn encoder(target: Target, heap: usize) -> Encoder {
    Encoder {
        bytes: Vec::new(),
        x86_fixed_base: None,
        functions: Vec::new(),
        globals: Vec::new(),
        imports: Vec::new(),
        target,
        heap,
        alignment: 16,
        needs_heap: false,
        cooperative: target == Target::RustLinux,
        calls: Vec::new(),
        indirect: 0,
        register_params: false,
        incoming: 0,
        result_slot: 0,
        homes: Default::default(),
        spare: false,
        process: None,
    }
}
fn compile(
    units: Vec<Vec<Word>>,
    runtime: bool,
    target: Target,
    level: crate::Optimization,
    warnings: &mut Vec<crate::Diagnostic>,
) -> Result<Object> {
    let (prefix, bodies) = library::select(&units)?;
    let mut c = Compiler::default();
    c.prelude(prefix)?;
    if runtime {
        for body in bodies {
            c.runtime_definition(body)?;
        }
    } else {
        c.imports_only();
        for unit in units {
            c.unit(unit)?;
        }
    }
    let bindings = c.linkage();
    let (mut m, layout) = c.finish_mapped(true)?;
    warnings.append(&mut m.warnings);
    level.run(&mut m, Some(target));
    let zero_base = m.zero_base();
    let mut e = encoder(target, m.memory_size().next_multiple_of(16));
    // Every emitted definition may be reached through a public entry.
    // Locally defined, direct-only private helpers still have a complete
    // caller set, even when the rest of the image is linked later.
    e.select_calls(&m, &vec![true; m.funcs.len()], Some(&bindings.functions));
    let mut obj = Object {
        data: m.data,
        bss: m.zero_size,
        alignment: m.zero_align,
        ..Object::default()
    };
    let mut funcs = Vec::new();
    for (id, f) in m.funcs.iter().enumerate() {
        let start = e.bytes.len();
        if !f.ops.is_empty() {
            e.register_params = e.uses_registers(id);
            e.function(f)?;
        }
        if id == m.main && id != 0 {
            obj.argc = f.params.len();
        }
        funcs.push(obj.symbols.len());
        let public = bindings.functions.contains(&id);
        obj.symbols.push(Symbol {
            name: if public {
                f.name.clone()
            } else {
                format!(".Lfunc{id}")
            },
            section: u8::from(!f.ops.is_empty()),
            value: if f.ops.is_empty() { 0 } else { start },
            size: e.bytes.len() - start,
            public,
            code: true,
        });
    }
    for (pos, id) in core::mem::take(&mut e.functions) {
        // A register-only callee has no address references and cannot
        // escape the unit. Direct calls and tail jumps use a displacement
        // within the single text section, unchanged by the final link.
        if e.uses_registers(id) {
            e.relocate(pos, obj.symbols[funcs[id]].value)?;
        } else {
            obj.refs.push((pos, funcs[id]));
        }
    }
    let mut imports = BTreeMap::new();
    for (pos, name) in e.imports {
        let id = *imports.entry(name.clone()).or_insert_with(|| {
            let id = obj.symbols.len();
            obj.symbols.push(Symbol {
                name: format!(".Limport.{name}"),
                public: true,
                ..Symbol::default()
            });
            id
        });
        obj.refs.push((pos, id));
    }
    let mut data = BTreeMap::new();
    for (pos, (name, defined, size)) in bindings.objects {
        // Literal pooling in finish determines the final base of .bss.
        let addr = layout.address(pos, zero_base);
        let section = if addr >= zero_base { 7 } else { 2 };
        data.insert(addr, obj.symbols.len());
        obj.symbols.push(Symbol {
            name,
            section: if defined { section } else { 0 },
            value: if !defined {
                0
            } else if section == 7 {
                addr - zero_base
            } else {
                addr
            },
            size: if defined { size } else { 0 },
            public: true,
            code: false,
        });
    }
    for (pos, off) in e.globals {
        let id = *data.entry(off).or_insert_with(|| {
            let id = obj.symbols.len();
            obj.symbols.push(if off == 0 {
                Symbol {
                    name: "__rcc_record_lock".into(),
                    public: true,
                    ..Symbol::default()
                }
            } else if off == e.heap {
                Symbol {
                    name: "__rcc_heap".into(),
                    public: true,
                    ..Symbol::default()
                }
            } else {
                Symbol {
                    name: format!(".Ldata{off}"),
                    section: if off >= zero_base { 7 } else { 2 },
                    value: if off >= zero_base {
                        off - zero_base
                    } else {
                        off
                    },
                    ..Symbol::default()
                }
            });
            id
        });
        obj.refs.push((pos, id));
    }
    obj.text = e.bytes;
    obj.refs.sort_unstable();
    Ok(obj)
}
pub fn relocatable(
    units: Vec<Vec<Word>>,
    target: Target,
    optimize: bool,
    assembly: bool,
) -> Result<Vec<u8>> {
    relocatable_with_warnings(units, target, optimize, assembly, &mut Vec::new())
}
pub fn relocatable_with_warnings(
    units: Vec<Vec<Word>>,
    target: Target,
    optimize: impl Into<crate::Optimization>,
    assembly: bool,
    warnings: &mut Vec<crate::Diagnostic>,
) -> Result<Vec<u8>> {
    let obj = compile(units, false, target, optimize.into(), warnings)?;
    if assembly {
        obj.assembly(target)
    } else if target.is_macos() {
        macho::write(&obj, target)
    } else if target.is_windows() {
        coff::write(&obj, target)
    } else {
        Ok(obj.elf(target))
    }
}
fn push64(b: &mut Vec<u8>, x: usize) {
    b.extend_from_slice(&(x as u64).to_le_bytes());
}
fn push32(b: &mut Vec<u8>, x: usize) {
    b.extend_from_slice(&(x as u32).to_le_bytes());
}
fn strtab(b: &mut Vec<u8>, s: &str) -> usize {
    let i = b.len();
    b.extend_from_slice(s.as_bytes());
    b.push(0);
    i
}
fn tag(target: Target) -> u8 {
    match target.operating_system() {
        crate::OperatingSystem::Linux => 0,
        crate::OperatingSystem::RustLinux => 1,
        crate::OperatingSystem::MacOS => 2,
        crate::OperatingSystem::Windows => 3,
    }
}
impl Object {
    fn details(&self, target: Target) -> Vec<u8> {
        let mut meta = ABI_TAG.to_vec();
        meta.extend([
            tag(target),
            self.argc as u8,
            self.alignment.trailing_zeros() as u8,
            0,
        ]);
        for sym in &self.symbols {
            push64(&mut meta, sym.size | (usize::from(sym.code) << 63));
        }
        meta
    }
    fn metadata(&mut self, target: Target, meta: &[u8]) -> Result<()> {
        if meta.len() != 8 + self.symbols.len() * 8
            || &meta[..4] != ABI_TAG
            || meta[4] != tag(target)
        {
            return Err(invalid());
        }
        self.argc = meta[5] as usize;
        self.alignment = 1usize.checked_shl(u32::from(meta[6])).ok_or_else(invalid)?;
        if !(16..=MAX_ALIGN).contains(&self.alignment) || self.bss > i32::MAX as usize {
            return Err(invalid());
        }
        for (i, sym) in self.symbols.iter_mut().enumerate() {
            let field = word(meta, 8 + i * 8)?;
            sym.size = field & !(1 << 63);
            sym.code = field >> 63 != 0;
            match sym.section {
                0 if sym.value == 0 => {}
                1 if sym.code => {
                    slice(&self.text, sym.value, sym.size)?;
                }
                2 if !sym.code => {
                    slice(&self.data, sym.value, sym.size)?;
                }
                7 if !sym.code && sym.value < self.bss && sym.size <= self.bss - sym.value => {}
                _ => return Err(invalid()),
            }
        }
        Ok(())
    }
    fn assembly(&self, target: Target) -> Result<Vec<u8>> {
        let mut out = String::new();
        let mut line =
            |text: &str| writeln!(out, "{text}").map_err(|_| error(0, "assembly formatting"));
        if target.arch == Architecture::Riscv64 {
            line(".option norvc")?;
            line(".option norelax")?;
        }
        for (sec, bytes) in [(1, &self.text), (2, &self.data)] {
            line(if sec == 1 { ".text" } else { ".data" })?;
            if sec == 2 {
                line(&format!(".balign {}", self.alignment))?;
            }
            let mut labels = BTreeMap::<usize, Vec<&Symbol>>::new();
            for s in self.symbols.iter().filter(|s| s.section == sec) {
                labels.entry(s.value).or_default().push(s);
            }
            let mut refs = self.refs.iter().peekable();
            let mut pos = 0;
            while pos < bytes.len() {
                if let Some(syms) = labels.get(&pos) {
                    for s in syms {
                        if s.public {
                            line(&format!(".globl {}", s.name))?;
                        }
                        line(&format!("{}:", s.name))?;
                    }
                }
                if sec == 1
                    && let Some(&(at, id)) = refs.peek().copied()
                    && at == pos
                {
                    let name = &self.symbols[id].name;
                    if target.arch == Architecture::Riscv64 {
                        let reg = riscv64::pair(bytes, pos)?;
                        if reg == 1 {
                            line(&format!("    call {name}"))?;
                        } else {
                            line(&format!(".Lpc{pos}:"))?;
                            line(&format!("    auipc x{reg}, %pcrel_hi({name})"))?;
                            line(&format!("    addi x{reg}, x{reg}, %pcrel_lo(.Lpc{pos})"))?;
                        }
                        pos += 4;
                    } else if target.arch == Architecture::Aarch64 {
                        let op = aarch64::word(bytes, pos)?;
                        if op == 0x94000000 {
                            line(&format!("    bl {name}"))?;
                        } else {
                            let reg = op & 31;
                            if target.is_macos() {
                                line(&format!("    adrp x{reg}, {name}@PAGE"))?;
                                line(&format!("    add x{reg}, x{reg}, {name}@PAGEOFF"))?;
                            } else {
                                line(&format!("    adrp x{reg}, {name}"))?;
                                line(&format!("    add x{reg}, x{reg}, :lo12:{name}"))?;
                            }
                            pos += 4;
                        }
                    } else {
                        line(&format!("    .long {name} - . - 4"))?;
                    }
                    refs.next();
                    pos += 4;
                } else {
                    line(&format!("    .byte 0x{:02x}", bytes[pos]))?;
                    pos += 1;
                }
            }
        }
        line(if target.is_macos() {
            ".section __DATA,__bss,zerofill"
        } else {
            ".bss"
        })?;
        line(&format!(".balign {}", self.alignment))?;
        let mut zeros: Vec<_> = self.symbols.iter().filter(|s| s.section == 7).collect();
        zeros.sort_by_key(|s| s.value);
        let mut pos = 0;
        for sym in zeros {
            if sym.value > pos {
                line(&format!("    .zero {}", sym.value - pos))?;
                pos = sym.value;
            }
            if sym.public {
                line(&format!(".globl {}", sym.name))?;
            }
            line(&format!("{}:", sym.name))?;
        }
        if self.bss > pos {
            line(&format!("    .zero {}", self.bss - pos))?;
        }
        Ok(out.into_bytes())
    }
    fn elf(&self, target: Target) -> Vec<u8> {
        let mut strings = vec![0];
        let mut syms = vec![0; 24];
        let mut indices = vec![0; self.symbols.len()];
        let mut first = 1;
        // R_RISCV_PCREL_LO12_I references the AUIPC instruction, not
        // the target. Give each high half its own local anchor symbol.
        if target.arch == Architecture::Riscv64 {
            for &(pos, _) in &self.refs {
                if !riscv64::call(&self.text, pos) {
                    push32(&mut syms, strtab(&mut strings, &format!(".Lpc{pos}")));
                    syms.extend([0, 0, 1, 0]);
                    push64(&mut syms, pos);
                    push64(&mut syms, 0);
                    first += 1;
                }
            }
        }
        for public in [false, true] {
            for (i, s) in self
                .symbols
                .iter()
                .enumerate()
                .filter(|(_, s)| s.public == public)
            {
                indices[i] = syms.len() / 24;
                push32(&mut syms, strtab(&mut strings, &s.name));
                syms.extend([
                    u8::from(public) * 16 + if s.code { 2 } else { 1 },
                    0,
                    s.section,
                    0,
                ]);
                push64(&mut syms, s.value);
                push64(&mut syms, s.size);
                if !public {
                    first += 1;
                }
            }
        }
        let mut rel = Vec::new();
        let mut anchor = 0;
        for &(pos, id) in &self.refs {
            let mut add = |at, kind, bias: i64| {
                push64(&mut rel, at);
                push32(&mut rel, kind);
                let index = if kind == 24 {
                    anchor += 1;
                    anchor
                } else {
                    indices[id]
                };
                push32(&mut rel, index);
                rel.extend_from_slice(&bias.to_le_bytes());
            };
            match target.arch {
                Architecture::Riscv64 => {
                    if riscv64::call(&self.text, pos) {
                        add(pos, 19, 0); // CALL_PLT
                    } else {
                        add(pos, 23, 0); // PCREL_HI20
                        add(pos + 4, 24, 0); // PCREL_LO12_I
                    }
                }
                Architecture::X86_64 => add(pos, 2, -4), // R_X86_64_PC32
                Architecture::Aarch64 => {
                    if self.text[pos..pos + 4] == 0x94000000u32.to_le_bytes() {
                        add(pos, 283, 0); // R_AARCH64_CALL26
                    } else {
                        add(pos, 275, 0); // ADR_PREL_PG_HI21
                        add(pos + 4, 277, 0); // ADD_ABS_LO12_NC
                    }
                }
            }
        }
        let mut meta = ABI_TAG.to_vec();
        meta.extend([tag(target), self.argc as u8]);
        let mut out = vec![0; 64];
        out[..7].copy_from_slice(b"\x7fELF\x02\x01\x01");
        out[16] = 1;
        out[18] = target.machine();
        out[48] = target.elf_flags();
        out[20] = 1;
        out[52] = 64;
        out[58] = 64;
        out[60] = 9;
        out[62] = 8;
        let mut headers = vec![0; 64];
        let mut names = vec![0];
        let mut section = |name: &str, ty, flags, bytes: &[u8], link, info, stride| {
            push32(&mut headers, strtab(&mut names, name));
            push32(&mut headers, ty);
            let align = if name == ".data" || ty == 8 {
                self.alignment
            } else {
                8
            };
            out.resize(out.len().next_multiple_of(align), 0);
            let size = if ty == 8 { self.bss } else { bytes.len() };
            for v in [flags, 0, out.len(), size] {
                push64(&mut headers, v);
            }
            push32(&mut headers, link);
            push32(&mut headers, info);
            push64(&mut headers, align);
            push64(&mut headers, stride);
            out.extend_from_slice(bytes);
        };
        section(".text", 1, 6, &self.text, 0, 0, 0);
        section(".data", 1, 3, &self.data, 0, 0, 0);
        section(".rela.text", 4, 0, &rel, 4, 1, 24);
        section(".symtab", 2, 0, &syms, 5, first, 24);
        section(".strtab", 3, 0, &strings, 0, 0, 0);
        section(".rcc", 1, 0, &meta, 0, 0, 0);
        section(".bss", 8, 3, &[], 0, 0, 0);
        // The section string table includes its own name.
        let mut table = names.clone();
        strtab(&mut table, ".shstrtab");
        let name = names.len();
        out.resize(out.len().next_multiple_of(8), 0);
        push32(&mut headers, name);
        push32(&mut headers, 3);
        for v in [0, 0, out.len(), table.len(), 0, 8, 0] {
            push64(&mut headers, v);
        }
        out.extend(table);
        out.resize(out.len().next_multiple_of(8), 0);
        let at = out.len() as u64;
        out[40..48].copy_from_slice(&at.to_le_bytes());
        out.extend(headers);
        out
    }
}
fn invalid() -> crate::Diagnostic {
    error(0, "invalid or incompatible RustCC object")
}
fn slice(b: &[u8], off: usize, n: usize) -> Result<&[u8]> {
    b.get(off..off.checked_add(n).ok_or_else(invalid)?)
        .ok_or_else(invalid)
}
fn word(b: &[u8], off: usize) -> Result<usize> {
    let v = u64::from_le_bytes(slice(b, off, 8)?.try_into().map_err(|_| invalid())?);
    usize::try_from(v).map_err(|_| invalid())
}
fn u32_field(b: &[u8], off: usize) -> Result<usize> {
    Ok(u32::from_le_bytes(slice(b, off, 4)?.try_into().map_err(|_| invalid())?) as usize)
}
fn string_at(table: &[u8], offset: usize) -> Result<&str> {
    let bytes = table.get(offset..).ok_or_else(invalid)?;
    let end = bytes.iter().position(|&b| b == 0).ok_or_else(invalid)?;
    core::str::from_utf8(&bytes[..end]).map_err(|_| invalid())
}
fn read(b: &[u8], target: Target) -> Result<Object> {
    if target.is_macos() {
        return macho::read(b, target);
    }
    if target.is_windows() {
        return coff::read(b, target);
    }
    if slice(b, 0, 7)? != b"\x7fELF\x02\x01\x01"
        || slice(b, 16, 4)? != [1, 0, target.machine(), 0]
        || slice(b, 48, 4)? != [target.elf_flags(), 0, 0, 0]
        || slice(b, 58, 6)? != [64, 0, 9, 0, 8, 0]
    {
        return Err(invalid());
    }
    let headers = slice(b, word(b, 40)?, 9 * 64)?;
    let bss = word(headers, 7 * 64 + 32)?;
    let alignment = word(headers, 7 * 64 + 48)?;
    if slice(headers, 7 * 64 + 4, 4)? != [8, 0, 0, 0]
        || bss > i32::MAX as usize
        || !alignment.is_power_of_two()
        || !(16..=MAX_ALIGN).contains(&alignment)
    {
        return Err(invalid());
    }
    let section = |i: usize| slice(b, word(headers, i * 64 + 24)?, word(headers, i * 64 + 32)?);
    let meta = section(6)?;
    if meta.len() != 6 || &meta[..4] != ABI_TAG || meta[4] != tag(target) {
        return Err(invalid());
    }
    let mut obj = Object {
        bss,
        alignment,
        text: section(1)?.to_vec(),
        data: section(2)?.to_vec(),
        argc: meta[5].into(),
        ..Object::default()
    };
    let rel = section(3)?;
    let syms = section(4)?;
    let strings = section(5)?;
    if !rel.len().is_multiple_of(24) || !syms.len().is_multiple_of(24) {
        return Err(invalid());
    }
    for s in syms.as_chunks::<24>().0.iter().skip(1) {
        let start = word(s, 0)? & 0xffff_ffff;
        let name = string_at(strings, start)?;
        let section = s[6];
        let value = word(s, 8)?;
        let size = word(s, 16)?;
        match section {
            0 if value == 0 => {}
            1 => {
                slice(&obj.text, value, size)?;
            }
            2 => {
                slice(&obj.data, value, size)?;
            }
            7 if value < obj.bss && size <= obj.bss - value => {}
            _ => return Err(invalid()),
        }
        obj.symbols.push(Symbol {
            name: name.into(),
            section,
            value,
            size,
            public: s[4] >> 4 == 1,
            code: s[4] & 15 == 2,
        });
    }
    let mut rel = rel.as_chunks::<24>().0.iter();
    let mut end = 0;
    while let Some(r) = rel.next() {
        let at = word(r, 0)?;
        slice(&obj.text, at, 4)?;
        let info = word(r, 8)?;
        let id = info >> 32;
        if id == 0 || id > obj.symbols.len() || at < end {
            return Err(invalid());
        }
        let kind = info as u32;
        let bias = word(r, 16)?;
        end = at + 4;
        match target.arch {
            Architecture::X86_64 if kind == 2 && bias == usize::MAX - 3 => {}
            Architecture::Riscv64 if at.is_multiple_of(4) && bias == 0 => {
                let reg = riscv64::pair(&obj.text, at)?;
                if kind == 23 && reg != 1 {
                    let lo = rel.next().ok_or_else(invalid)?;
                    let aux = word(lo, 8)?;
                    let index = (aux >> 32).checked_sub(1).ok_or_else(invalid)?;
                    let anchor = obj.symbols.get(index).ok_or_else(invalid)?;
                    if word(lo, 0)? != at + 4
                        || aux as u32 != 24
                        || word(lo, 16)? != 0
                        || anchor.section != 1
                        || anchor.value != at
                        || anchor.public
                        || anchor.code
                        || anchor.size != 0
                    {
                        return Err(invalid());
                    }
                } else if kind != 19 || reg != 1 || !obj.symbols[id - 1].code {
                    return Err(invalid());
                }
                end += 4;
            }
            Architecture::Aarch64 if at.is_multiple_of(4) && bias == 0 => {
                let op = aarch64::word(&obj.text, at)?;
                if kind == 275 && op & !31 == 0x90000000 {
                    let low = rel.next().ok_or_else(invalid)?;
                    let reg = op & 31;
                    if word(low, 0)? != at + 4
                        || word(low, 8)? != (id << 32 | 277)
                        || word(low, 16)? != 0
                        || aarch64::word(&obj.text, at + 4)? != (0x91000000 | reg << 5 | reg)
                    {
                        return Err(invalid());
                    }
                    end += 4;
                } else if kind != 283 || op != 0x94000000 || !obj.symbols[id - 1].code {
                    return Err(invalid());
                }
            }
            _ => return Err(invalid()),
        }
        obj.refs.push((at, id - 1));
    }
    Ok(obj)
}
pub fn link(
    files: &[Vec<u8>],
    units: Vec<Vec<Word>>,
    target: Target,
    optimize: bool,
) -> Result<Vec<u8>> {
    link_with_warnings(files, units, target, optimize, &mut Vec::new())
}
pub fn link_with_warnings(
    files: &[Vec<u8>],
    units: Vec<Vec<Word>>,
    target: Target,
    optimize: impl Into<crate::Optimization>,
    warnings: &mut Vec<crate::Diagnostic>,
) -> Result<Vec<u8>> {
    let optimize = optimize.into();
    let mut objects = Vec::new();
    for b in files {
        objects.push(read(b, target)?);
    }
    if !units.is_empty() {
        objects.push(compile(units, false, target, optimize, warnings)?);
    }
    let mut required = String::new();
    for obj in &objects {
        for &(_, id) in &obj.refs {
            let sym = &obj.symbols[id];
            if sym.section == 0 && !sym.name.starts_with(".Limport.") {
                required.push_str(&sym.name);
                required.push(' ');
            }
        }
    }
    // Supply only runtime symbols referenced by input objects.
    let imports = pp::tokens(&required, 0)?;
    let runtime = compile(vec![imports], true, target, optimize, warnings)?;
    objects.insert(0, runtime);
    let mut e = encoder(target, 0);
    let mut defs = BTreeMap::new();
    let mut inits = Vec::new();
    let mut data = Vec::new();
    let mut offsets = Vec::new();
    let mut argc = 0;
    let mut zero = objects
        .iter()
        .try_fold(0usize, |n, o| {
            n.checked_next_multiple_of(o.alignment)?
                .checked_add(o.data.len())
        })
        .filter(|&n| n <= i32::MAX as usize)
        .ok_or_else(invalid)?;
    for obj in &objects {
        zero = zero.next_multiple_of(obj.alignment);
        let bss_base = zero;
        zero = zero
            .checked_add(obj.bss.next_multiple_of(16))
            .filter(|&z| z <= i32::MAX as usize)
            .ok_or_else(invalid)?;
        let code = e.bytes.len();
        e.raw(&obj.text);
        let base = data.len().next_multiple_of(obj.alignment);
        data.resize(base, 0);
        data.extend_from_slice(&obj.data);
        offsets.push((code, base, bss_base));
        let init = obj
            .symbols
            .iter()
            .find(|s| !s.public && s.name == ".Lfunc0" && s.section == 1)
            .ok_or_else(invalid)?;
        inits.push(code + init.value);
        for sym in obj.symbols.iter().filter(|s| s.public && s.section != 0) {
            if sym.name == "main" {
                argc = obj.argc;
            }
            let off = match sym.section {
                1 => code,
                7 => bss_base,
                _ => base,
            };
            if defs
                .insert(&sym.name, (sym.section, off + sym.value))
                .is_some()
            {
                return Err(error(0, format!("duplicate definition of '{}'", sym.name)));
            }
        }
    }
    let mut entry = encoder(target, zero);
    entry.alignment = objects.iter().map(|obj| obj.alignment).max().unwrap_or(16);
    let &(1, main) = defs
        .get(&String::from("main"))
        .ok_or_else(|| error(0, "undefined main"))?
    else {
        return Err(invalid());
    };
    let main_id = inits.len();
    inits.push(main);
    let finish = if let Some(&(1, end)) = defs.get(&String::from("__rcc_finish")) {
        inits.push(end);
        Some(main_id + 1)
    } else {
        None
    };
    entry.bytes.resize(entry_offset(target), 0);
    startup(&mut entry, argc, main_id, finish, main_id)?;
    let start = entry.bytes.len();
    for (at, id) in core::mem::take(&mut entry.functions) {
        entry.relocate(at, start + inits[id])?;
    }
    entry.raw(&e.bytes);
    for (obj, (code, base, bss_base)) in objects.iter().zip(offsets) {
        for &(at, id) in &obj.refs {
            let s = &obj.symbols[id];
            let at = start + code + at;
            if s.section == 0
                && let Some(name) = s.name.strip_prefix(".Limport.")
            {
                entry.imports.push((at, name.into()));
                continue;
            }
            let (section, value) = match s.section {
                1 => (1, s.value + code),
                2 => (2, s.value + base),
                7 => (7, s.value + bss_base),
                _ if s.name == "__rcc_record_lock" => (2, 0),
                _ if s.name == "__rcc_heap" => {
                    entry.needs_heap = true;
                    (2, entry.heap)
                }
                _ => *defs
                    .get(&s.name)
                    .ok_or_else(|| error(0, format!("undefined symbol '{}'", s.name)))?,
            };
            if s.code != (section == 1) {
                return Err(error(0, format!("conflicting symbol '{}'", s.name)));
            }
            if section == 1 {
                entry.relocate(at, start + value)?;
            } else {
                entry.globals.push((at, value));
            }
        }
    }
    image(entry, &data)
}
