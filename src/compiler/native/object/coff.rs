//! Microsoft COFF objects with x64 and ARM64 relocations. Program symbols
//! retain their ordinary C spelling. .rcc stores the RustCC ABI details.
use super::super::pe;
use super::*;
const HEADER: usize = 192;
const OVERFLOW: usize = 0x01000000;
fn short(out: &mut [u8], at: usize, value: usize) {
    out[at..at + 2].copy_from_slice(&(value as u16).to_le_bytes());
}
fn int(out: &mut [u8], at: usize, value: usize) {
    out[at..at + 4].copy_from_slice(&(value as u32).to_le_bytes());
}
fn half(b: &[u8], at: usize) -> Result<usize> {
    Ok(u16::from_le_bytes(slice(b, at, 2)?.try_into().map_err(|_| invalid())?) as usize)
}
pub(super) fn write(obj: &Object, target: Target) -> Result<Vec<u8>> {
    let mut out = vec![0; HEADER];
    short(&mut out, 0, pe::machine(target));
    short(&mut out, 2, 4);
    let meta = obj.details(target);
    let mut count = obj.refs.len();
    if target.arch == Architecture::Aarch64 {
        for &(at, _) in &obj.refs {
            count += usize::from(aarch64::word(&obj.text, at)? != 0x94000000);
        }
    }
    let overflow = count >= 65535;
    let sections: [(&[u8], &[u8], usize); 4] = [
        (
            b".text",
            &obj.text,
            0x60500020 | if overflow { OVERFLOW } else { 0 },
        ),
        (
            b".data",
            &obj.data,
            0xc0000040 | ((obj.alignment.trailing_zeros() as usize + 1) << 20),
        ),
        (
            b".bss",
            &[],
            0xc0000080 | ((obj.alignment.trailing_zeros() as usize + 1) << 20),
        ),
        (b".rcc", &meta, 0x40400840),
    ];
    for (i, (name, bytes, attributes)) in sections.into_iter().enumerate() {
        let at = 20 + 40 * i;
        out[at..at + name.len()].copy_from_slice(name);
        int(
            &mut out,
            at + 16,
            if i == 2 { obj.bss } else { bytes.len() },
        );
        if !bytes.is_empty() {
            let base = out.len().next_multiple_of(16);
            out.resize(base, 0);
            int(&mut out, at + 20, base);
            out.extend_from_slice(bytes);
        }
        int(&mut out, at + 36, attributes);
    }
    if !obj.refs.is_empty() {
        let at = out.len();
        int(&mut out, 44, at);
        short(&mut out, 52, count.min(65535));
        if overflow {
            push32(&mut out, count + 1);
            out.extend_from_slice(&[0; 6]);
        }
        for &(offset, id) in &obj.refs {
            push32(&mut out, offset);
            push32(&mut out, id);
            if target.arch == Architecture::Aarch64 {
                if aarch64::word(&obj.text, offset)? == 0x94000000 {
                    out.extend_from_slice(&[3, 0]); // BRANCH26
                } else {
                    out.extend_from_slice(&[4, 0]); // PAGEBASE_REL21
                    push32(&mut out, offset + 4);
                    push32(&mut out, id);
                    out.extend_from_slice(&[6, 0]); // PAGEOFFSET_12A
                }
            } else {
                out.extend_from_slice(&[4, 0]); // AMD64_REL32
            }
        }
    }
    let symbols = out.len();
    int(&mut out, 8, symbols);
    int(&mut out, 12, obj.symbols.len());
    let mut strings = vec![0; 4];
    for s in &obj.symbols {
        if s.name.len() <= 8 {
            let end = out.len() + 8;
            out.extend_from_slice(s.name.as_bytes());
            out.resize(end, 0);
        } else {
            push32(&mut out, 0);
            push32(&mut out, strtab(&mut strings, &s.name));
        }
        push32(&mut out, s.value);
        let section = if s.section == 7 { 3 } else { s.section };
        out.extend([
            section,
            0,
            if s.code { 0x20 } else { 0 },
            0,
            if s.public { 2 } else { 3 },
            0,
        ]);
    }
    let n = strings.len();
    int(&mut strings, 0, n);
    out.extend(strings);
    if out.len() > u32::MAX as usize {
        return Err(error(0, "COFF object too large"));
    }
    Ok(out)
}
pub(super) fn read(b: &[u8], target: Target) -> Result<Object> {
    slice(b, 0, HEADER)?;
    if half(b, 0)? != pe::machine(target) || half(b, 2)? != 4 || half(b, 16)? != 0 {
        return Err(invalid());
    }
    let section = |i: usize| slice(b, 20 + i * 40, 40);
    let payload = |s: &[u8]| slice(b, u32_field(s, 20)?, u32_field(s, 16)?);
    let text = section(0)?;
    let mut obj = Object {
        text: payload(text)?.to_vec(),
        data: payload(section(1)?)?.to_vec(),
        bss: u32_field(section(2)?, 16)?,
        ..Object::default()
    };
    let at = u32_field(b, 8)?;
    let syms = slice(b, at, 18 * u32_field(b, 12)?)?;
    let strings = at + syms.len();
    let table = slice(b, strings, u32_field(b, strings)?)?;
    for s in syms.as_chunks::<18>().0 {
        let name = if u32_field(s, 0)? == 0 {
            string_at(table, u32_field(s, 4)?)?
        } else {
            let n = s[..8].iter().position(|&c| c == 0).unwrap_or(8);
            core::str::from_utf8(&s[..n]).map_err(|_| invalid())?
        };
        if s[17] != 0 || !matches!(s[16], 2 | 3) {
            return Err(invalid());
        }
        let section = match half(s, 12)? {
            0 => 0,
            1 => 1,
            2 => 2,
            3 => 7,
            _ => return Err(invalid()),
        };
        obj.symbols.push(Symbol {
            name: name.into(),
            value: u32_field(s, 8)?,
            section,
            public: s[16] == 2,
            ..Symbol::default()
        });
    }
    obj.metadata(target, payload(section(3)?)?)?;
    let mut count = half(text, 32)?;
    let mut start = u32_field(text, 24)?;
    if u32_field(text, 36)? & OVERFLOW != 0 {
        if count != 65535 {
            return Err(invalid());
        }
        count = u32_field(b, start)?.checked_sub(1).ok_or_else(invalid)?;
        start += 10;
    }
    let rel = slice(b, start, 10 * count)?;
    let mut end = 0;
    let mut records = rel.as_chunks::<10>().0.iter();
    while let Some(rec) = records.next() {
        let at = u32_field(rec, 0)?;
        let id = u32_field(rec, 4)?;
        if at < end || id >= obj.symbols.len() {
            return Err(invalid());
        }
        let kind = half(rec, 8)?;
        let word = u32_field(&obj.text, at)?;
        end = at + 4;
        if target.arch == Architecture::Aarch64 {
            if !at.is_multiple_of(4) {
                return Err(invalid());
            }
            match kind {
                3 if word == 0x94000000 && obj.symbols[id].code => {}
                4 if word & !31 == 0x90000000 => {
                    let low = records.next().ok_or_else(invalid)?;
                    let r = word & 31;
                    if u32_field(low, 0)? != end
                        || u32_field(low, 4)? != id
                        || half(low, 8)? != 6
                        || u32_field(&obj.text, end)? != (0x91000000 | r << 5 | r)
                    {
                        return Err(invalid());
                    }
                    end += 4;
                }
                _ => return Err(invalid()),
            }
        } else if kind != 4 || word != 0 {
            return Err(invalid());
        }
        obj.refs.push((at, id));
    }
    Ok(obj)
}
