//! Relocatable Mach-O. The section contents, nlist entries and relocation
//! records are ordinary Mach-O data. __rustcc adds type and size information
//! for undefined declarations and the private C calling convention.
use super::super::mach;
use super::*;
const SEG: usize = 32;
const SECT: usize = SEG + 72;
const SYM: usize = SECT + 80 * 4;
const HEAD: usize = 480;
fn fixed(out: &mut Vec<u8>, s: &str) {
    let end = out.len() + 16;
    out.extend_from_slice(s.as_bytes());
    out.resize(end, 0);
}
fn words(out: &mut Vec<u8>, w: &[usize]) {
    for &v in w {
        push32(out, v);
    }
}
pub(super) fn write(obj: &Object, target: Target) -> Result<Vec<u8>> {
    let (processor, subtype) = mach::cpu(target);
    let meta = obj.details(target);
    let data = obj.text.len().next_multiple_of(obj.alignment);
    let attr = (data + obj.data.len()).next_multiple_of(8);
    let bss = (attr + meta.len()).next_multiple_of(obj.alignment);
    let reloc = HEAD + bss;
    let mut out = vec![0; HEAD];
    out.extend_from_slice(&obj.text);
    out.resize(HEAD + data, 0);
    out.extend_from_slice(&obj.data);
    out.resize(HEAD + attr, 0);
    out.extend_from_slice(&meta);
    out.resize(reloc, 0);
    for &(at, id) in obj.refs.iter().rev() {
        if id >= 1 << 24 {
            return Err(error(0, "too many Mach-O symbols"));
        }
        if target.arch == Architecture::X86_64 {
            let rel = if at > 0 && obj.text[at - 1] == 0xe8 {
                0x2d000000
            } else {
                0x1d000000
            };
            words(&mut out, &[at, rel | id]); // X86_64_RELOC_BRANCH or SIGNED
        } else if aarch64::word(&obj.text, at)? == 0x94000000 {
            words(&mut out, &[at, 0x2d000000 | id]); // BRANCH26
        } else {
            words(&mut out, &[at + 4, 0x4c000000 | id, at, 0x3d000000 | id]); // PAGEOFF12, PAGE21
        }
    }
    let sym = out.len();
    let mut strings = vec![0];
    for s in &obj.symbols {
        let (section, value) = match s.section {
            0 => (0, 0),
            1 => (1, s.value),
            2 => (2, data + s.value),
            7 => (4, bss + s.value),
            _ => return Err(invalid()),
        };
        let name = strtab(&mut strings, &format!("_{}", s.name));
        push32(&mut out, name);
        out.extend([
            if section == 0 {
                1
            } else {
                14 + u8::from(s.public)
            },
            section,
            0,
            0,
        ]);
        push64(&mut out, value);
    }
    let table = out.len();
    out.extend_from_slice(&strings);
    out.resize(out.len().next_multiple_of(8), 0);
    let mut h = Vec::new();
    words(
        &mut h,
        &[
            0xfeedfacf,
            processor as usize,
            subtype as usize,
            1,
            3,
            SYM + 48 - SEG,
            0,
            0,
        ],
    );
    words(&mut h, &[0x19, SYM - SEG]);
    fixed(&mut h, "");
    for n in [0, bss + obj.bss, HEAD, bss] {
        push64(&mut h, n);
    }
    words(&mut h, &[7, 7, 4, 0]);
    for (section, seg, addr, len, flags) in [
        ("__text", "__TEXT", 0, obj.text.len(), 0x80000400),
        ("__data", "__DATA", data, obj.data.len(), 0),
        ("__rustcc", "__DATA", attr, meta.len(), 0),
        ("__bss", "__DATA", bss, obj.bss, 1),
    ] {
        fixed(&mut h, section);
        fixed(&mut h, seg);
        push64(&mut h, addr);
        push64(&mut h, len);
        let (r, n) = if section == "__text" {
            (reloc, (sym - reloc) / 8)
        } else {
            (0, 0)
        };
        words(
            &mut h,
            &[
                if flags == 1 { 0 } else { HEAD + addr },
                if section == "__rustcc" {
                    3
                } else if matches!(section, "__data" | "__bss") {
                    obj.alignment.trailing_zeros() as usize
                } else {
                    4
                },
                r,
                n,
                flags,
                0,
                0,
                0,
            ],
        );
    }
    words(
        &mut h,
        &[
            2,
            24,
            sym,
            obj.symbols.len(),
            table,
            out.len() - table,
            0x32,
            24,
            1,
            12 << 16,
            12 << 16,
            0,
        ],
    );
    out[..h.len()].copy_from_slice(&h);
    Ok(out)
}
pub(super) fn read(b: &[u8], target: Target) -> Result<Object> {
    let (processor, subtype) = mach::cpu(target);
    slice(b, 0, HEAD)?;
    if u32_field(b, 0)? != 0xfeedfacf
        || u32_field(b, 4)? != processor as usize
        || u32_field(b, 8)? != subtype as usize
        || u32_field(b, 12)? != 1
        || u32_field(b, SEG)? != 0x19
        || u32_field(b, SEG + 64)? != 4
        || u32_field(b, SYM)? != 2
    {
        return Err(invalid());
    }
    let sec = |i: usize| slice(b, SECT + 80 * i, 80);
    let bytes = |s: &[u8]| slice(b, u32_field(s, 48)?, word(s, 40)?);
    let text = sec(0)?;
    let data = sec(1)?;
    let meta = sec(2)?;
    let zero = sec(3)?;
    let mut obj = Object {
        text: bytes(text)?.to_vec(),
        data: bytes(data)?.to_vec(),
        bss: word(zero, 40)?,
        ..Object::default()
    };
    let table = slice(b, u32_field(b, SYM + 16)?, u32_field(b, SYM + 20)?)?;
    let symbols = slice(b, u32_field(b, SYM + 8)?, 16 * u32_field(b, SYM + 12)?)?;
    for s in symbols.as_chunks::<16>().0 {
        let name = string_at(table, u32_field(s, 0)?)?
            .strip_prefix('_')
            .ok_or_else(invalid)?;
        let (section, base) = match s[5] {
            0 => (0, 0),
            1 => (1, 0),
            2 => (2, word(data, 32)?),
            4 => (7, word(zero, 32)?),
            _ => return Err(invalid()),
        };
        let value = word(s, 8)?.checked_sub(base).ok_or_else(invalid)?;
        obj.symbols.push(Symbol {
            name: name.into(),
            section,
            value,
            public: s[4] & 1 != 0,
            ..Symbol::default()
        });
    }
    obj.metadata(target, bytes(meta)?)?;
    let r = slice(b, u32_field(text, 56)?, 8 * u32_field(text, 60)?)?;
    let mut rel = r.as_chunks::<8>().0.iter().rev();
    let mut end = 0;
    while let Some(rec) = rel.next() {
        let at = u32_field(rec, 0)?;
        let kind = u32_field(rec, 4)?;
        let id = kind & 0xffffff;
        if at < end || id >= obj.symbols.len() {
            return Err(invalid());
        }
        if target.arch == Architecture::X86_64 {
            if at == 0
                || u32_field(&obj.text, at)? != 0
                || match kind >> 24 {
                    0x2d => obj.text[at - 1] != 0xe8 || !obj.symbols[id].code,
                    0x1d => false,
                    _ => true,
                }
            {
                return Err(invalid());
            }
            end = at + 4;
            obj.refs.push((at, id));
            continue;
        }
        if !at.is_multiple_of(4) {
            return Err(invalid());
        }
        let op = aarch64::word(&obj.text, at)?;
        end = at + 4;
        if kind >> 24 == 0x3d && op & !31 == 0x90000000 {
            let low = rel.next().ok_or_else(invalid)?;
            let reg = op & 31;
            if u32_field(low, 0)? != at + 4
                || u32_field(low, 4)? != (0x4c000000 | id)
                || aarch64::word(&obj.text, at + 4)? != (0x91000000 | reg << 5 | reg)
            {
                return Err(invalid());
            }
            end += 4;
        } else if kind >> 24 != 0x2d || op != 0x94000000 || !obj.symbols[id].code {
            return Err(invalid());
        }
        obj.refs.push((at, id));
    }
    Ok(obj)
}
