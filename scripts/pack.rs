//! Store the runtime in one pool with offsets rather than a pair of fat
//! pointers per declaration and definition. In a RustLinux process the
//! compiler image and its heap also compete for the same 2 MiB mapping.
//! Substitute frequent byte pairs there, keeping each part independently
//! decodable. Host builds retain zero-copy access to plain source.
use std::path::Path;

pub fn runtime(dir: &Path, parts: &[&str]) -> Vec<u32> {
    let mut code: Vec<_> = parts.iter().map(|s| s.as_bytes().to_vec()).collect();
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("none") {
        let dictionary = compact(&mut code);
        for (src, encoded) in parts.iter().zip(&code) {
            let decoded = encoded
                .iter()
                .flat_map(|&b| dictionary[b as usize].iter().copied());
            assert!(src.bytes().eq(decoded), "runtime dictionary mismatch");
        }
        let mut table = String::from("const DICTIONARY: &[&[u8]; 256] = &[");
        for word in dictionary {
            table.push_str(&format!("&{word:?},"));
        }
        table.push_str("];");
        std::fs::write(dir.join("dictionary.rs"), table).unwrap();
    }
    let mut pool = Vec::new();
    let mut offsets = vec![0];
    for part in code {
        pool.extend(part);
        offsets.push(u32::try_from(pool.len()).expect("embedded sources exceed 4 GiB"));
    }
    std::fs::write(dir.join("library.bin"), pool).unwrap();
    offsets
}

fn compact(parts: &mut [Vec<u8>]) -> Vec<Vec<u8>> {
    let mut dictionary: Vec<_> = (0..=255u8).map(|b| vec![b]).collect();
    let mut used = [false; 256];
    for &b in parts.iter().flatten() {
        used[b as usize] = true;
    }
    let mut counts = vec![0u32; 1 << 16];
    for symbol in (0..=255u8).filter(|&b| !used[b as usize]) {
        counts.fill(0);
        let (mut freq, mut key) = (0, 0);
        for part in parts.iter() {
            for pair in part.windows(2) {
                let k = u16::from_be_bytes([pair[0], pair[1]]);
                let n = &mut counts[k as usize];
                *n += 1;
                if *n > freq {
                    freq = *n;
                    key = k;
                }
            }
        }
        if freq < 3 {
            break;
        }
        let [a, b] = key.to_be_bytes();
        let mut word = dictionary[a as usize].clone();
        word.extend_from_slice(&dictionary[b as usize]);
        dictionary[symbol as usize] = word;
        for part in parts.iter_mut() {
            let mut out = 0;
            let mut i = 0;
            while i < part.len() {
                if part[i] == a && part.get(i + 1) == Some(&b) {
                    part[out] = symbol;
                    i += 2;
                } else {
                    part[out] = part[i];
                    i += 1;
                }
                out += 1;
            }
            part.truncate(out);
        }
    }
    dictionary
}
