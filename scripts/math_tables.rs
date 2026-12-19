//! Fixed point constants for range reduction. No host transcendental
//! functions: use only integer arithmetic and exact power-of-two scaling.
//! Values have 120 fraction bits before splitting into two binary64 words.
use std::path::Path;
const ONE: u128 = 1 << 120;

fn product(a: u128, b: u128) -> u128 {
    // The factors are less than 4. Split into base 2^60 digits.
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

// Divide n/2 by a positive fixed-point value. The initial reduction
// leaves seven extra bits for n before the fractional long division.
fn half_ratio(n: u128, den: u128) -> u128 {
    let scaled = n * (ONE >> 8);
    let (mut q, mut rem) = (scaled / den, scaled % den);
    for _ in 0..127 {
        q <<= 1;
        rem <<= 1;
        if rem >= den {
            q += 1;
            rem -= den;
        }
    }
    q
}
fn two_over_root_pi() -> u128 {
    let pi = 4 * (atan(1, 2) + atan(1, 3));
    let mut r = 0;
    for bit in (0..120).rev() {
        let t = r + (1 << bit);
        if product(pi, product(t, t)) <= ONE {
            r = t;
        }
    }
    2 * r
}
// exp(x^2)*erfc(x). The expansion around zero avoids a long continued
// fraction below one. At and above one use Laplace's continued fraction.
fn scaled_erfc(i: u128, factor: u128) -> u128 {
    let x = i * ONE / 8;
    if i < 8 {
        let v = product(x, x);
        let (mut s, mut t, mut n) = (x, x, 3);
        while t != 0 {
            t = product(t, 2 * v) / n;
            s += t;
            n += 2;
        }
        return exp(v) - product(factor, s);
    }
    let mut t = 0;
    let terms = 80 + 76000 / (i * i);
    for n in (1..=terms).rev() {
        t = half_ratio(n, x + t);
    }
    product(factor, half_ratio(1, x + t))
}

// B_2, B_4, ..., B_28. These give the coefficients of Stirling's
// expansion as well as the tail of the harmonic series.
const BERNOULLI: [(i128, i128); 14] = [
    (1, 6),
    (-1, 30),
    (1, 42),
    (-1, 30),
    (5, 66),
    (-691, 2730),
    (7, 6),
    (-3617, 510),
    (43867, 798),
    (-174611, 330),
    (854513, 138),
    (-236364091, 2730),
    (8553103, 6),
    (-23749461029, 870),
];

fn gamma_series(ln2: u128) -> Vec<u8> {
    let mut euler = (1..=64).map(|i| ONE / i).sum::<u128>() as i128 - (6 * ln2 + ONE / 128) as i128;
    for (j, &(n, d)) in BERNOULLI.iter().take(10).enumerate() {
        let k = 2 * (j + 1) as i128;
        euler += n * ((ONE as i128) >> (6 * k)) / (k * d);
    }
    let mut bytes = pair(-euler).to_vec();
    // Euler's series transformation of the alternating zeta series.
    // ln Gamma(1+u) = -gamma*u + sum_{n>=2} zeta(n)*(-u)^n/n.
    for n in 2..=12 {
        let mut terms = [0i128; 120];
        for (i, t) in terms.iter_mut().enumerate() {
            *t = (ONE / (i as u128 + 1).pow(n)) as i128;
        }
        let mut eta = 0;
        for k in 1..=120 {
            eta += terms[0] >> k;
            for j in 0..120 - k {
                terms[j] -= terms[j + 1];
            }
        }
        let zeta = eta + eta / ((1 << (n - 1)) - 1);
        bytes.extend(pair((if n % 2 == 0 { zeta } else { -zeta }) / n as i128));
    }
    for (j, &(n, d)) in BERNOULLI.iter().enumerate() {
        let k = 2 * (j + 1) as i128;
        let shift = n.unsigned_abs().ilog2().saturating_sub(5);
        let coeff = (n << (120 - shift)) / (d * k * (k - 1));
        bytes.extend(scaled_pair(coeff, shift));
    }
    bytes
}

fn pair(x: i128) -> [u8; 16] {
    scaled_pair(x, 0)
}

fn scaled_pair(x: i128, shift: u32) -> [u8; 16] {
    let scale = (ONE >> shift) as f64;
    let high = x as f64;
    let low = (x - high as i128) as f64;
    let mut buf = [0; 16];
    buf[..8].copy_from_slice(&(high / scale).to_le_bytes());
    buf[8..].copy_from_slice(&(low / scale).to_le_bytes());
    buf
}

pub fn build(dir: &Path) {
    let factor = two_over_root_pi();
    let erfc: Vec<_> = (0..=220)
        .flat_map(|i| pair(scaled_erfc(i, factor) as i128))
        .collect();
    std::fs::write(dir.join("erfc-grid.bin"), erfc).unwrap();
    let ln2 = 2 * atanh(1, 3);
    std::fs::write(dir.join("gamma-grid.bin"), gamma_series(ln2)).unwrap();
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
