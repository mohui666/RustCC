//! Ad hoc linker signatures for local Mach-O execution. Each SHA-256 slot
//! covers one 4 KiB page of the finished file preceding LC_CODE_SIGNATURE.
use alloc::vec::Vec;

const BLOCK: usize = 4096;
const IDENT: &[u8] = b"rustcc.program\0\0";
const DIR: usize = 88 + IDENT.len();
pub(super) fn length(limit: usize) -> usize {
    20 + DIR + limit.div_ceil(BLOCK) * 32
}
pub(super) fn append(out: &mut Vec<u8>, text: usize) {
    let limit = out.len();
    let bytes = length(limit);
    let mut w = |n: u32| out.extend_from_slice(&n.to_be_bytes());
    // One embedded CodeDirectory, no certificates or special slots.
    for n in [
        0xfade0cc0,
        bytes as u32,
        1,
        0,
        20,
        0xfade0c02,
        (bytes - 20) as u32,
        0x20400,
        0x20002,
        DIR as u32,
        88,
        0,
        limit.div_ceil(BLOCK) as u32,
        limit as u32,
        0x2002000c,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        text as u32,
        0,
        1,
    ] {
        w(n);
    }
    out.extend_from_slice(IDENT);
    for at in (0..limit).step_by(BLOCK) {
        let h = sha256(&out[at..limit.min(at + BLOCK)]);
        out.extend_from_slice(&h);
    }
    debug_assert_eq!(out.len(), limit + bytes);
}

pub(super) fn sha256(input: &[u8]) -> [u8; 32] {
    let mut state = [
        0x6a09e667u32,
        0xbb67ae85,
        0x3c6ef372,
        0xa54ff53a,
        0x510e527f,
        0x9b05688c,
        0x1f83d9ab,
        0x5be0cd19,
    ];
    let (blocks, tail) = input.as_chunks::<64>();
    for b in blocks {
        compress(&mut state, b);
    }
    let mut last = [0_u8; 64];
    last[..tail.len()].copy_from_slice(tail);
    last[tail.len()] = 128;
    if tail.len() >= 56 {
        compress(&mut state, &last);
        last.fill(0);
    }
    last[56..].copy_from_slice(&((input.len() as u64) * 8).to_be_bytes());
    compress(&mut state, &last);
    let mut digest = [0; 32];
    for (slot, x) in digest.as_chunks_mut::<4>().0.iter_mut().zip(state) {
        slot.copy_from_slice(&x.to_be_bytes());
    }
    digest
}
fn compress(state: &mut [u32; 8], block: &[u8; 64]) {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut w = [0u32; 64];
    for (slot, &word) in w.iter_mut().zip(block.as_chunks::<4>().0) {
        *slot = u32::from_be_bytes(word);
    }
    for i in 16..64 {
        let x = w[i - 15];
        let y = w[i - 2];
        let s0 = x.rotate_right(7) ^ x.rotate_right(18) ^ (x >> 3);
        let s1 = y.rotate_right(17) ^ y.rotate_right(19) ^ (y >> 10);
        w[i] = w[i - 16]
            .wrapping_add(s0)
            .wrapping_add(w[i - 7])
            .wrapping_add(s1);
    }
    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
    for (word, k) in w.into_iter().zip(K) {
        let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
        let choose = (e & f) ^ (!e & g);
        let t = h
            .wrapping_add(s1)
            .wrapping_add(choose)
            .wrapping_add(k)
            .wrapping_add(word);
        let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
        let maj = (a & b) ^ (a & c) ^ (b & c);
        h = g;
        g = f;
        f = e;
        e = d.wrapping_add(t);
        d = c;
        c = b;
        b = a;
        a = t.wrapping_add(s0).wrapping_add(maj);
    }
    for (slot, x) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
        *slot = slot.wrapping_add(x);
    }
}

#[cfg(test)]
#[test]
fn known_digests() {
    use alloc::{format, string::String};
    let hex = |s: &[u8]| {
        sha256(s)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    };
    assert_eq!(
        hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
        "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
    );
}
