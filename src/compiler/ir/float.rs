//! Software rounding for the interpreter and translation-time evaluation.
//! Values are encoded exactly as in C memory. All nonzero finite numbers
//! have the form (-1)^sign * significand * 2^unit, including subnormals.
//! No operation changes the Rust host's floating-point environment.
use super::{B, K};

pub(crate) const DOWN: i64 = 0x2000;
pub(crate) const UP: i64 = 0x4000;
pub(crate) const ZERO: i64 = 0x6000;
const INVALID: i64 = 1;
const DIV_ZERO: i64 = 4;
const OVERFLOW: i64 = 8;
const UNDERFLOW: i64 = 16;
const INEXACT: i64 = 32;

#[derive(Clone, Copy)]
struct Format {
    frac: i32,
    bias: i32,
    sign: u64,
    infinity: u64,
}
#[derive(Clone, Copy)]
struct Finite {
    m: u128,
    unit: i32,
}
impl Format {
    fn new(k: K) -> Self {
        let (frac, bias) = if k == K::F { (23, 127) } else { (52, 1023) };
        Self {
            frac,
            bias,
            sign: k.sign_mask() as u64,
            infinity: ((2 * bias + 1) as u64) << frac,
        }
    }
    fn unpack(self, bits: u64) -> Finite {
        let e = (bits >> self.frac) as i32;
        let leading = 1u64 << self.frac;
        let m = (bits & (leading - 1)) | if e == 0 { 0 } else { leading };
        Finite {
            m: u128::from(m),
            unit: e.max(1) - self.bias - self.frac,
        }
    }
    fn overflow(self, sign: u64, fp: &mut i64) -> i64 {
        *fp |= OVERFLOW | INEXACT;
        let limit = match *fp & ZERO {
            DOWN => sign == 0,
            UP => sign != 0,
            ZERO => true,
            _ => false,
        };
        (sign | (self.infinity - u64::from(limit))) as i64
    }
    // Round once, after aligning to the destination's least significant
    // representable bit. A carry can promote a subnormal into a normal.
    fn pack(self, sign: u64, m: u128, unit: i32, fp: &mut i64) -> i64 {
        if m == 0 {
            return sign as i64;
        }
        let e = (unit + m.ilog2() as i32).max(1 - self.bias);
        if e > self.bias {
            return self.overflow(sign, fp);
        }
        let shift = e - self.frac - unit;
        let mut q = if shift <= 0 {
            (m << (-shift)) as u64
        } else {
            m.checked_shr(shift as u32).unwrap_or_default() as u64
        };
        let mut inexact = false;
        if shift > 0 {
            let rest = m & u128::MAX
                .checked_shr(128u32.saturating_sub(shift as u32))
                .unwrap_or_default();
            if rest != 0 {
                inexact = true;
                *fp |= INEXACT;
                let increment = match *fp & ZERO {
                    UP => sign == 0,
                    DOWN => sign != 0,
                    ZERO => false,
                    _ => {
                        shift <= 128 && {
                            let half = 1u128 << (shift - 1);
                            rest > half || rest == half && q & 1 != 0
                        }
                    }
                };
                q += u64::from(increment);
            }
        }
        let bits = (((e + self.bias - 1) as u64) << self.frac) + q;
        if bits >= self.infinity {
            return self.overflow(sign, fp);
        }
        if inexact && bits < 1u64 << self.frac {
            *fp |= UNDERFLOW
        }
        (bits | sign) as i64
    }
    fn invalid(self, fp: &mut i64) -> i64 {
        *fp |= INVALID;
        (self.infinity | (1u64 << (self.frac - 1))) as i64
    }
}

fn jam(x: u128, shift: u32) -> u128 {
    if shift >= 128 {
        return u128::from(x != 0);
    }
    (x >> shift) | u128::from(x & ((1u128 << shift) - 1) != 0)
}

pub(crate) fn binary(op: B, k: K, x: i64, y: i64, fp: &mut i64) -> Option<i64> {
    use B::*;
    debug_assert!(k.real());
    let f = Format::new(k);
    let (x, y) = (x as u64, y as u64);
    let (a, b) = (x & !f.sign, y & !f.sign);
    let quiet = 1u64 << (f.frac - 1);
    if a > f.infinity || b > f.infinity {
        if (a > f.infinity && a & quiet == 0)
            || (b > f.infinity && b & quiet == 0)
            || matches!(op, Lt | Gt | Le | Ge)
        {
            *fp |= INVALID;
        }
        if op.comparison() {
            return Some(i64::from(op == Ne));
        }
        let nan = if a > f.infinity { x } else { y };
        return Some((nan | quiet) as i64);
    }
    if op.comparison() {
        return op.eval(k, x as i64, y as i64);
    }
    let sign = (x ^ y) & f.sign;
    Some(match op {
        Add | Sub => {
            let sy = (y & f.sign) ^ if op == Sub { f.sign } else { 0 };
            let sx = x & f.sign;
            let (big, small, s) = if a >= b { (a, b, sx) } else { (b, a, sy) };
            if big == f.infinity {
                if small == big && sx != sy {
                    f.invalid(fp)
                } else {
                    (s | big) as i64
                }
            } else if big == small && sx != sy {
                if *fp & ZERO == DOWN { f.sign as i64 } else { 0 }
            } else if small == 0 {
                (big | s) as i64
            } else {
                let (p, q) = (f.unpack(big), f.unpack(small));
                // Cancellation can expose all bits for near operands. For
                // distant ones, three low bits include a sticky bit.
                let r = jam(q.m << 3, (p.unit - q.unit) as u32);
                let m = if sx == sy {
                    (p.m << 3) + r
                } else {
                    (p.m << 3) - r
                };
                f.pack(s, m, p.unit - 3, fp)
            }
        }
        Mul => {
            if a == f.infinity || b == f.infinity {
                if a == 0 || b == 0 {
                    f.invalid(fp)
                } else {
                    (sign | f.infinity) as i64
                }
            } else {
                let (p, q) = (f.unpack(a), f.unpack(b));
                f.pack(sign, p.m * q.m, p.unit + q.unit, fp)
            }
        }
        Div => {
            if (a == 0 && b == 0) || (a == f.infinity && b == f.infinity) {
                f.invalid(fp)
            } else if a == f.infinity || b == 0 {
                if a != f.infinity {
                    *fp |= DIV_ZERO
                }
                (sign | f.infinity) as i64
            } else if b == f.infinity || a == 0 {
                sign as i64
            } else {
                let (p, q) = (f.unpack(a), f.unpack(b));
                let shift = f.frac + 3 + q.m.ilog2() as i32 - p.m.ilog2() as i32;
                let num = p.m << shift;
                let quotient = (num / q.m) | u128::from(!num.is_multiple_of(q.m));
                f.pack(sign, quotient, p.unit - q.unit - shift, fp)
            }
        }
        _ => return None,
    })
}

pub(crate) fn cast(from: K, v: i64, to: K, fp: &mut i64) -> i64 {
    if from == to || !from.real() && !to.real() {
        return from.cast(v, to);
    }
    let (negative, m, unit) = if from.real() {
        let f = Format::new(from);
        let a = v as u64 & !f.sign;
        if a >= f.infinity {
            if !to.real() || a > f.infinity && a & (1 << (f.frac - 1)) == 0 {
                *fp |= INVALID
            }
            return from.cast(v, to);
        }
        let p = f.unpack(a);
        let neg = v as u64 & f.sign != 0;
        if !to.real() {
            if p.m != 0 {
                let top = p.unit + p.m.ilog2() as i32;
                let width = (8 * to.size()) as i32 - i32::from(!to.unsigned());
                let min = neg && !to.unsigned() && top == width && p.m.is_power_of_two();
                if top >= width && !min || to.unsigned() && neg && top >= 0 {
                    *fp |= INVALID
                } else if p.unit + (p.m.trailing_zeros() as i32) < 0 {
                    *fp |= INEXACT
                }
            }
            return from.cast(v, to);
        }
        (neg, p.m, p.unit)
    } else {
        let neg = !from.unsigned() && v < 0;
        (
            neg,
            u128::from(if neg { v.unsigned_abs() } else { v as u64 }),
            0,
        )
    };
    let f = Format::new(to);
    f.pack(if negative { f.sign } else { 0 }, m, unit, fp)
}

#[cfg(not(target_os = "none"))]
pub(crate) fn sqrt(x: i64, fp: &mut i64) -> i64 {
    let f = Format::new(K::D);
    let a = x as u64 & !f.sign;
    if a == 0 || x as u64 == f.infinity {
        return x;
    }
    if a > f.infinity {
        if a & (1 << (f.frac - 1)) == 0 {
            *fp |= INVALID
        }
        return x | (1 << (f.frac - 1));
    }
    if x < 0 {
        return f.invalid(fp);
    }
    let p = f.unpack(a);
    let mut shift = 2 * (f.frac + 3) - p.m.ilog2() as i32;
    shift += (p.unit - shift) & 1;
    let radicand = p.m << shift;
    let r = radicand.isqrt();
    let sticky = u128::from(r * r != radicand);
    f.pack(0, r | sticky, (p.unit - shift) / 2, fp)
}

// Integer tokens wider than the evaluation word retain the most
// significant bits and a sticky bit for the remaining limbs.
pub(crate) fn integer(
    negative: bool,
    precision: usize,
    high: u64,
    shift: usize,
    sticky: bool,
    mut mode: i64,
) -> (i64, bool) {
    let format = Format::new(if precision == 24 { K::F } else { K::D });
    let sign = if negative { format.sign } else { 0 };
    let m = (u128::from(high) << 1) | u128::from(sticky);
    mode &= ZERO;
    let value = format.pack(sign, m, shift.min(4096) as i32 - 1, &mut mode);
    (value, mode & INEXACT == 0)
}

// A leading minus applies after translating the positive constant.
pub(crate) fn hex(k: K, bits: u64, power: i64, sticky: bool, mut mode: i64) -> i64 {
    let m = (u128::from(bits) << 1) | u128::from(sticky);
    Format::new(k).pack(0, m, power.clamp(-4096, 4096) as i32 - 1, &mut mode)
}

pub(crate) fn decimal(k: K, raw: &str, mode: i64) -> Option<i64> {
    let nearest = if k == K::F {
        i64::from(raw.parse::<f32>().ok()?.to_bits())
    } else {
        raw.parse::<f64>().ok()?.to_bits() as i64
    };
    if mode == 0 {
        return Some(nearest);
    }
    let (mantissa, exponent) = raw.split_once(['e', 'E']).unwrap_or((raw, "0"));
    let f = Format::new(k);
    if nearest == 0 {
        let nonzero = mantissa.bytes().any(|b| matches!(b, b'1'..=b'9'));
        return Some(i64::from(mode == UP && nonzero));
    }
    if nearest as u64 == f.infinity {
        return Some(nearest - i64::from(mode != UP));
    }
    // Compare with the nearest binary result written in exact decimal.
    // Only the binary side needs multiword arithmetic. Its length is
    // bounded by the format, even for arbitrarily long input tokens.
    let exp = exponent.parse::<i64>().ok()?;
    let before = mantissa.find('.').unwrap_or(mantissa.len());
    let leading = mantissa
        .bytes()
        .filter(|b| *b != b'.')
        .take_while(|b| *b == b'0')
        .count();
    let length = exp.saturating_add(before as i64 - leading as i64);
    let p = f.unpack(nearest as u64);
    let exact = decimal_digits(p);
    let target = exact.len() as i64 + i64::from(p.unit.min(0));
    let cmp = length.cmp(&target).then_with(|| {
        mantissa
            .bytes()
            .filter(|b| *b != b'.')
            .skip(leading)
            .chain(core::iter::repeat(b'0'))
            .take(mantissa.len().max(exact.len()))
            .cmp(
                exact
                    .bytes()
                    .chain(core::iter::repeat(b'0'))
                    .take(mantissa.len().max(exact.len())),
            )
    });
    Some(match mode {
        UP if cmp.is_gt() => nearest + 1,
        DOWN | ZERO if cmp.is_lt() => nearest - 1,
        _ => nearest,
    })
}

fn decimal_digits(p: Finite) -> alloc::string::String {
    use core::fmt::Write;
    const BASE: u64 = 1_000_000_000;
    let (base, chunk) = if p.unit < 0 { (5u64, 13) } else { (2u64, 29) };
    let mut parts = alloc::vec![p.m as u64 % BASE];
    if p.m as u64 >= BASE {
        parts.push(p.m as u64 / BASE)
    }
    let mut remaining = p.unit.unsigned_abs();
    while remaining != 0 {
        let n = remaining.min(chunk);
        remaining -= n;
        let factor = base.pow(n);
        let mut carry = 0;
        for part in &mut parts {
            let v = *part * factor + carry;
            *part = v % BASE;
            carry = v / BASE;
        }
        while carry != 0 {
            parts.push(carry % BASE);
            carry /= BASE
        }
    }
    let mut s = alloc::format!("{}", parts.pop().unwrap());
    for d in parts.iter().rev() {
        write!(s, "{d:09}").unwrap()
    }
    s
}

#[cfg(all(test, not(target_os = "none")))]
mod tests {
    use super::*;

    #[test]
    fn nearest_matches_host_for_finite_operands() {
        let mut seed = 0x2ea5_4b80_a327_516du64;
        let mut sample = |k| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            let f = Format::new(k);
            let frac = (1u64 << f.frac) - 1;
            let mask = if seed & 0x100 == 0 {
                f.infinity - 1
            } else {
                frac
            };
            (seed & (mask | f.sign)) as i64
        };
        for k in [K::F, K::D] {
            let other = if k == K::F { K::D } else { K::F };
            for _ in 0..16000 {
                let x = sample(k);
                let y = sample(k);
                for b in [B::Add, B::Sub, B::Mul, B::Div] {
                    let nearest = b.eval(k, x, y).unwrap();
                    let software = binary(b, k, x, y, &mut 0).unwrap();
                    assert_eq!(nearest, software, "{k:?} {x:x} {b:?} {y:x}");
                }
                assert_eq!(cast(k, x, other, &mut 0), k.cast(x, other));
                for from in [K::L, K::UL] {
                    assert_eq!(cast(from, x, k, &mut 0), from.cast(x, k));
                }
                if k == K::D {
                    let positive = x & i64::MAX;
                    let nearest = f64::from_bits(positive as u64).sqrt().to_bits();
                    assert_eq!(sqrt(positive, &mut 0) as u64, nearest);
                }
            }
        }
    }
    #[test]
    fn directed_extremes_and_exceptions() {
        let one = 1.0f64.to_bits() as i64;
        let max = f64::MAX.to_bits() as i64;
        let mut fp = UP;
        assert_eq!(binary(B::Add, K::D, one, 1, &mut fp), Some(one + 1));
        assert_eq!(fp, UP | INEXACT);
        assert_eq!(binary(B::Mul, K::D, 1, 1, &mut fp), Some(1));
        assert_eq!(fp, UP | INEXACT | UNDERFLOW);
        fp = DOWN;
        assert_eq!(binary(B::Sub, K::D, one, 1, &mut fp), Some(one - 1));
        assert_eq!(binary(B::Sub, K::D, one, one, &mut fp), Some(i64::MIN));
        assert_eq!(binary(B::Add, K::D, max, max, &mut fp), Some(max));
        assert_eq!(fp, DOWN | INEXACT | OVERFLOW);
        fp = ZERO;
        assert_eq!(binary(B::Div, K::D, one, 0, &mut fp), Some(max + 1));
        assert_eq!(fp, ZERO | DIV_ZERO);
        let nan = binary(B::Div, K::D, 0, 0, &mut fp).unwrap();
        assert!(f64::from_bits(nan as u64).is_nan());
        assert_eq!(fp, ZERO | DIV_ZERO | INVALID);
    }
}
