//! Thin position-independent Mach-O images. dyld binds the OS entry points
//! in a single chain of non-lazy pointers at the beginning of __DATA.
use super::*;
use alloc::{collections::BTreeMap, string::String};
mod sign;

pub(super) const HEADER: usize = 1280;
pub(super) fn cpu(target: Target) -> (u32, u32) {
    match target.arch {
        Architecture::Aarch64 => (0x0100000c, 0),
        Architecture::X86_64 => (0x01000007, 3),
        Architecture::Riscv64 => unreachable!(),
    }
}
const BASE: usize = 1 << 32;
const MIN_OS: u32 = 12 << 16;
fn words(out: &mut Vec<u8>, w: &[u32]) {
    for n in w {
        out.extend_from_slice(&n.to_le_bytes());
    }
}
fn quad(out: &mut Vec<u8>, x: usize) {
    out.extend_from_slice(&(x as u64).to_le_bytes());
}
fn name(out: &mut Vec<u8>, value: &str) {
    let end = out.len() + 16;
    out.extend_from_slice(value.as_bytes());
    out.resize(end, 0);
}
struct Section<'a> {
    name: &'a str,
    addr: usize,
    len: usize,
    offset: usize,
    align: u32,
    flags: u32,
}
fn segment(
    h: &mut Vec<u8>,
    seg: &str,
    vm: (usize, usize),
    file: (usize, usize),
    prot: u32,
    sections: &[Section<'_>],
) {
    words(h, &[0x19, 72 + 80 * sections.len() as u32]);
    name(h, seg);
    for n in [vm.0, vm.1, file.0, file.1] {
        quad(h, n);
    }
    words(h, &[prot, prot, sections.len() as u32, 0]);
    for s in sections {
        name(h, s.name);
        name(h, seg);
        quad(h, s.addr);
        quad(h, s.len);
        words(h, &[s.offset as u32, s.align, 0, 0, s.flags, 0, 0, 0]);
    }
}
fn string_cmd(h: &mut Vec<u8>, cmd: u32, fields: &[u32], s: &str) {
    let off = 12 + 4 * fields.len();
    let n = (off + s.len() + 1).next_multiple_of(8);
    let end = h.len() + n;
    words(h, &[cmd, n as u32, off as u32]);
    words(h, fields);
    h.extend_from_slice(s.as_bytes());
    h.resize(end, 0);
}
fn fixups(imports: &[String], data_start: usize, page: usize) -> Vec<u8> {
    let n = imports.len() as u32;
    let mut out = Vec::new();
    // DYLD_CHAINED_PTR_64_OFFSET, library ordinal 1 (libSystem).
    words(
        &mut out,
        &[
            0,
            32,
            80,
            80 + 4 * n,
            n,
            1,
            0,
            0,
            4,
            0,
            0,
            24,
            0,
            0,
            24,
            page as u32 | (6 << 16),
        ],
    );
    quad(&mut out, data_start);
    words(&mut out, &[0, 1]);
    let mut strs = vec![0];
    for s in imports {
        words(&mut out, &[1 | (strs.len() as u32) << 9]);
        strs.push(b'_');
        strs.extend_from_slice(s.as_bytes());
        strs.push(0);
    }
    out.extend_from_slice(&strs);
    out.resize(out.len().next_multiple_of(8), 0);
    out
}
fn symbols(out: &mut Vec<u8>, imports: &[String]) -> [u32; 4] {
    let start = out.len();
    let mut names = Vec::from(&b"\0_main\0"[..]);
    words(out, &[1, 0x10f]);
    quad(out, BASE + HEADER);
    for name in imports {
        words(out, &[names.len() as u32, 0x01000001]);
        quad(out, 0);
        names.push(b'_');
        names.extend_from_slice(name.as_bytes());
        names.push(0);
    }
    let table = out.len();
    out.extend_from_slice(&names);
    out.resize(out.len().next_multiple_of(16), 0);
    [
        start as u32,
        1 + imports.len() as u32,
        table as u32,
        (out.len() - table) as u32,
    ]
}
pub(super) fn image(mut e: Encoder, data: &[u8]) -> Result<Vec<u8>> {
    let (processor, subtype) = cpu(e.target);
    let page = if e.target.arch == Architecture::X86_64 {
        4096
    } else {
        16384
    };
    let code = e.bytes.len();
    let text = code.next_multiple_of(page);
    let mut names = Vec::new();
    let mut indices = BTreeMap::new();
    for (at, name) in core::mem::take(&mut e.imports) {
        let i = *indices.entry(name.clone()).or_insert_with(|| {
            names.push(name);
            names.len() - 1
        });
        e.relocate(at, text + 8 * i)?;
    }
    if names.is_empty() || names.len() > page / 8 {
        return Err(error(0, "invalid Mach-O binding table"));
    }
    let slots = (8 * names.len()).next_multiple_of(e.alignment);
    let start = text + slots;
    for (at, value) in core::mem::take(&mut e.globals) {
        e.relocate(at, start + value)?;
    }
    let mut out = e.bytes;
    out.resize(text, 0);
    for i in 0..names.len() {
        let next = usize::from(i + 1 < names.len()) << 52;
        quad(&mut out, (1 << 63) | next | i);
    }
    out.resize(start, 0);
    let initialized = data.iter().rposition(|&b| b != 0).map_or(0, |n| n + 1);
    out.extend_from_slice(&data[..initialized]);
    let file_data = (out.len() - text).next_multiple_of(page);
    let mem = slots + e.heap + if e.needs_heap { 512 * 1024 } else { 0 };
    let vm_data = mem.max(file_data).next_multiple_of(page);
    let link = text + file_data;
    out.resize(link, 0);
    let fix = fixups(&names, text, page);
    out.extend_from_slice(&fix);
    let syms = symbols(&mut out, &names);
    let limit = out.len();
    let signature = sign::length(limit);
    let link_bytes = limit - link + signature;
    if limit > u32::MAX as usize {
        return Err(error(0, "Mach-O image too large"));
    }
    let uuid = sign::sha256(&out[HEADER..]);
    let mut h = vec![0; 32];
    segment(&mut h, "__PAGEZERO", (0, BASE), (0, 0), 0, &[]);
    segment(
        &mut h,
        "__TEXT",
        (BASE, text),
        (0, text),
        5,
        &[Section {
            name: "__text",
            addr: BASE + HEADER,
            len: code - HEADER,
            offset: HEADER,
            align: 4,
            flags: 0x80000400,
        }],
    );
    segment(
        &mut h,
        "__DATA",
        (BASE + text, vm_data),
        (text, file_data),
        3,
        &[
            Section {
                name: "__data",
                addr: BASE + text,
                len: slots + initialized,
                offset: text,
                align: 4,
                flags: 0,
            },
            Section {
                name: "__bss",
                addr: BASE + start + initialized,
                len: mem.saturating_sub(slots + initialized),
                offset: 0,
                align: 0,
                flags: 1,
            },
        ],
    );
    segment(
        &mut h,
        "__LINKEDIT",
        (BASE + text + vm_data, link_bytes.next_multiple_of(page)),
        (link, link_bytes),
        1,
        &[],
    );
    words(&mut h, &[0x80000034, 16, link as u32, fix.len() as u32]);
    words(&mut h, &[2, 24]);
    words(&mut h, &syms);
    words(&mut h, &[0xb, 80, 0, 0, 0, 1, 1, names.len() as u32]);
    h.resize(h.len() + 48, 0);
    string_cmd(&mut h, 14, &[], "/usr/lib/dyld");
    words(&mut h, &[0x1b, 24]);
    h.extend_from_slice(&uuid[..16]);
    words(&mut h, &[0x32, 24, 1, MIN_OS, MIN_OS, 0]);
    words(&mut h, &[0x80000028, 24, HEADER as u32, 0, 0, 0]);
    string_cmd(
        &mut h,
        12,
        &[2, 0x10000, 0x10000],
        "/usr/lib/libSystem.B.dylib",
    );
    words(&mut h, &[0x1d, 16, limit as u32, signature as u32]);
    let mut header = Vec::new();
    words(
        &mut header,
        &[
            0xfeedfacf,
            processor,
            subtype,
            2,
            13,
            (h.len() - 32) as u32,
            0x200085,
            0,
        ],
    );
    h[..32].copy_from_slice(&header);
    assert!(h.len() <= HEADER);
    out[..h.len()].copy_from_slice(&h);
    sign::append(&mut out, text);
    Ok(out)
}
