//! Static ELF64, one read/execute segment. Writable data lives on the stack.
use alloc::{vec, vec::Vec};
pub fn executable(code: &[u8]) -> Vec<u8> {
    let mut out = vec![0; 0x1000];
    out.extend_from_slice(code);
    let len = out.len() as u64;
    out[..7].copy_from_slice(b"\x7fELF\x02\x01\x01");
    for (i, v) in [(16, 2u16), (18, 62), (52, 64), (54, 56), (56, 1)] {
        out[i..i + 2].copy_from_slice(&v.to_le_bytes());
    }
    for (i, v) in [(20, 1u32), (64, 1), (68, 5)] {
        out[i..i + 4].copy_from_slice(&v.to_le_bytes());
    }
    const BASE: u64 = 0x4000_0000;
    for (i, v) in [
        (24, BASE + 4096),
        (32, 64),
        (80, BASE),
        (88, BASE),
        (96, len),
        (104, len),
        (112, 4096),
    ] {
        out[i..i + 8].copy_from_slice(&v.to_le_bytes());
    }
    out
}
