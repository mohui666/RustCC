//! RustCC relocatable ELF objects. Each architecture owns its relocation kinds.
//! Code uses our stack ABI. The .rcc section identifies the ABI, system
//! call target and main signature, so we never silently mix incompatible code.
use super::{Architecture, Encoder, aarch64, entry_offset, image, startup};
use crate::{
    Result, Target,
    compiler::{
        library,
        parser::Compiler,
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

// Float arguments and results carry binary32 object bits.
const ABI_TAG: &[u8; 4] = b"RCC3";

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
    text: Vec<u8>,
    data: Vec<u8>,
    symbols: Vec<Symbol>,
    refs: Vec<(usize, usize)>,
    argc: usize,
}
fn encoder(target: Target, heap: usize) -> Encoder {
    Encoder {
        bytes: Vec::new(),
        functions: Vec::new(),
        globals: Vec::new(),
        target,
        heap,
        needs_heap: false,
        cooperative: target == Target::RustLinux,
        variadic: Vec::new(),
        incoming: 0,
        result_slot: 0,
    }
}
fn compile(
    units: Vec<Vec<Word>>,
    runtime: bool,
    target: Target,
    optimize: bool,
    warnings: &mut Vec<crate::Diagnostic>,
) -> Result<Object> {
    let (prefix, bodies) = library::select(&units)?;
    let mut c = Compiler::default();
    c.prelude(prefix)?;
    if runtime {
        for body in bodies {
            c.runtime_unit(library::runtime_tokens(body)?)?;
        }
    } else {
        c.imports_only();
        for unit in units {
            c.unit(unit)?;
        }
    }
    let bindings = c.linkage();
    let mut m = c.finish(true)?;
    warnings.append(&mut m.warnings);
    let zero_base = m.zero_base();
    let mut e = encoder(target, m.memory_size().next_multiple_of(16));
    let mut obj = Object {
        data: m.data,
        bss: m.zero_size,
        ..Object::default()
    };
    let mut funcs = Vec::new();
    for (id, f) in m.funcs.iter_mut().enumerate() {
        if optimize {
            f.optimize();
        }
        let start = e.bytes.len();
        if !f.ops.is_empty() {
            e.function(f)?;
        }
        if id == m.main && id != 0 {
            obj.argc = f.params;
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
    for (pos, id) in e.functions {
        obj.refs.push((pos, funcs[id]));
    }
    let mut data = BTreeMap::new();
    for (pos, (name, defined, size)) in bindings.objects {
        data.insert(pos, obj.symbols.len());
        obj.symbols.push(Symbol {
            name,
            section: if defined { 7 } else { 0 },
            value: if defined { pos - zero_base } else { 0 },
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
    optimize: bool,
    assembly: bool,
    warnings: &mut Vec<crate::Diagnostic>,
) -> Result<Vec<u8>> {
    let obj = compile(units, false, target, optimize, warnings)?;
    if assembly {
        obj.assembly(target)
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
    u8::from(target == Target::RustLinux)
}
impl Object {
    fn assembly(&self, target: Target) -> Result<Vec<u8>> {
        let mut out = String::new();
        let mut line =
            |text: &str| writeln!(out, "{text}").map_err(|_| error(0, "assembly formatting"));
        for (sec, bytes) in [(1, &self.text), (2, &self.data)] {
            line(if sec == 1 { ".text" } else { ".data" })?;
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
                    if target.arch == Architecture::Aarch64 {
                        let op = aarch64::word(bytes, pos)?;
                        if op == 0x94000000 {
                            line(&format!("    bl {name}"))?;
                        } else {
                            let reg = op & 31;
                            line(&format!("    adrp x{reg}, {name}"))?;
                            line(&format!("    add x{reg}, x{reg}, :lo12:{name}"))?;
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
        line(".bss")?;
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
        for &(pos, id) in &self.refs {
            let mut add = |at, kind, bias: i64| {
                push64(&mut rel, at);
                push32(&mut rel, kind);
                push32(&mut rel, indices[id]);
                rel.extend_from_slice(&bias.to_le_bytes());
            };
            match target.arch {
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
            out.resize(out.len().next_multiple_of(8), 0);
            let size = if ty == 8 { self.bss } else { bytes.len() };
            for v in [flags, 0, out.len(), size] {
                push64(&mut headers, v);
            }
            push32(&mut headers, link);
            push32(&mut headers, info);
            push64(&mut headers, 8);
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
fn read(b: &[u8], target: Target) -> Result<Object> {
    if slice(b, 0, 7)? != b"\x7fELF\x02\x01\x01"
        || slice(b, 16, 4)? != [1, 0, target.machine(), 0]
        || slice(b, 58, 6)? != [64, 0, 9, 0, 8, 0]
    {
        return Err(invalid());
    }
    let headers = slice(b, word(b, 40)?, 9 * 64)?;
    let bss = word(headers, 7 * 64 + 32)?;
    if slice(headers, 7 * 64 + 4, 4)? != [8, 0, 0, 0] || bss > 128 * 1024 * 1024 {
        return Err(invalid());
    }
    let section = |i: usize| slice(b, word(headers, i * 64 + 24)?, word(headers, i * 64 + 32)?);
    let meta = section(6)?;
    if meta.len() != 6 || &meta[..4] != ABI_TAG || meta[4] != tag(target) {
        return Err(invalid());
    }
    let mut obj = Object {
        bss,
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
        let rest = strings.get(start..).ok_or_else(invalid)?;
        let end = rest.iter().position(|&x| x == 0).ok_or_else(invalid)?;
        let name = core::str::from_utf8(&rest[..end]).map_err(|_| invalid())?;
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
    optimize: bool,
    warnings: &mut Vec<crate::Diagnostic>,
) -> Result<Vec<u8>> {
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
            if sym.section == 0 {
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
        .map(|o| o.data.len().next_multiple_of(16))
        .sum::<usize>();
    for obj in &objects {
        let bss_base = zero;
        zero = zero
            .checked_add(obj.bss.next_multiple_of(16))
            .filter(|&z| z <= i32::MAX as usize)
            .ok_or_else(invalid)?;
        let code = e.bytes.len();
        e.raw(&obj.text);
        let base = data.len().next_multiple_of(16);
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
