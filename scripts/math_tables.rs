//! Fixed point constants for range reduction. No host transcendental
//! functions: use only integer arithmetic and exact power-of-two scaling.
//! Values have 120 fraction bits before splitting into two binary64 words.
use std::path::Path;
const ONE: u128 = 1 << 120;

fn product(a: u128, b: u128) -> u128 {
    // Both inputs are in [0,1]. Split into base 2^60 digits.
    let mask = (1 << 60) - 1;
    let (x, y) = (a >> 60, a & mask);
    let (u, v) = (b >> 60, b & mask);
    x * u + ((x * v + y * u + ((y * v) >> 60)) >> 60)
}

fn exp(x: u128) -> u128 {
    let mut sum = ONE;
    let mut term = x;
    let mut i = 2;
    while term != 0 {
        sum += term;
        term = product(term, x) / i;
        i += 1;
    }
    sum
}

// Folding the angle by the tangent subtraction identity keeps x <= 1/2.
// The two odd-power series differ only in their alternating signs.
fn odd_series(num: u128, den: u128, alternating: bool) -> u128 {
    let x = ONE * num / den;
    let square = product(x, x);
    let mut term = x;
    let mut res = 0;
    let mut k = 1;
    while term != 0 {
        if alternating && k & 2 != 0 {
            res -= term / k;
        } else {
            res += term / k;
        }
        term = product(term, square);
        k += 2;
    }
    res
}

fn atan(num: u128, den: u128) -> u128 {
    odd_series(num, den, true)
}

fn atanh(num: u128, den: u128) -> u128 {
    odd_series(num, den, false)
}

fn sincos(x: u128, cosine: bool) -> u128 {
    let square = product(x, x);
    let mut term = if cosine { ONE } else { x };
    let mut sum = term;
    let mut k = if cosine { 2 } else { 3 };
    while term != 0 {
        term = product(term, square) / (k * (k - 1));
        if k & 2 == 0 {
            sum += term;
        } else {
            sum -= term;
        }
        k += 2;
    }
    sum
}

fn pair(x: i128) -> [u8; 16] {
    let high = x as f64;
    let low = (x - high as i128) as f64;
    let mut buf = [0; 16];
    buf[..8].copy_from_slice(&(high / ONE as f64).to_le_bytes());
    buf[8..].copy_from_slice(&(low / ONE as f64).to_le_bytes());
    buf
}

pub fn build(dir: &Path) {
    let ln2 = 2 * atanh(1, 3);
    let power: Vec<_> = (0..64)
        .flat_map(|j| pair(exp(j * ln2 / 64) as i128))
        .collect();
    // frexp and a single adjustment reduce inputs to [sqrt(1/2),sqrt(2)].
    // Round to 1+k/64 and use log(c) = 2*atanh((c-1)/(c+1)).
    let log: Vec<_> = (-19i128..=27)
        .flat_map(|k| {
            let t = atanh(k.unsigned_abs(), (128 + k) as u128);
            pair(k.signum() * 2 * t as i128)
        })
        .collect();
    // atan(i/32) = atan(1/2) + atan((2i-32)/(64+i)) above 1/2.
    let angles: Vec<_> = (0..=32)
        .flat_map(|i| {
            let x = if i <= 16 {
                atan(i, 32)
            } else {
                atan(1, 2) + atan(2 * i - 32, 64 + i)
            };
            pair(x as i128)
        })
        .collect();
    std::fs::write(dir.join("atan-grid.bin"), angles).unwrap();
    let trig: Vec<_> = (0..=50)
        .flat_map(|i| {
            let x = i * ONE / 64;
            [false, true]
                .into_iter()
                .flat_map(move |cosine| pair(sincos(x, cosine) as i128))
        })
        .collect();
    std::fs::write(dir.join("trig-grid.bin"), trig).unwrap();
    std::fs::write(dir.join("exp-grid.bin"), power).unwrap();
    std::fs::write(dir.join("log-grid.bin"), log).unwrap();
}
