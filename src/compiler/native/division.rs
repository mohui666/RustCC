//! Exact quotients for integer division by invariant non-power-of-two
//! divisors. Form a rounded-up reciprocal at translation time; a high
//! multiply and shift replace the run-time division.
use super::K;

#[derive(Clone, Copy, Debug)]
pub(super) struct Reciprocal {
    pub multiplier: u64,
    pub shift: u8,
    pub adjust: bool,
    pub magnitude: u64,
    pub negative: bool,
    pub signed: bool,
    pub word: bool,
}

impl Reciprocal {
    pub fn new(k: K, n: i64) -> Option<Self> {
        if !matches!(k, K::I | K::U | K::L | K::UL) || n != k.normalize(n) {
            return None;
        }
        let signed = !k.unsigned();
        let magnitude = if signed { n.unsigned_abs() } else { n as u64 };
        if magnitude <= 1 || magnitude.is_power_of_two() {
            return None;
        }
        Some(Self::compute(
            magnitude,
            (k.size() * 8) as u32,
            signed,
            signed && n < 0,
        ))
    }

    fn compute(magnitude: u64, bits: u32, signed: bool, negative: bool) -> Self {
        let d = magnitude as u128;
        let log = magnitude.ilog2();
        let mut shift = log - u32::from(signed);
        let p = 1u128 << (bits + shift);
        let (q, r) = (p / d, p % d);
        // For m=ceil(p/d), x*m/p differs from x/d by less than
        // 1/d if (d-r)*|x|<p. Equality is possible only at the negative
        // endpoint, where rounding down and then adding one is exact.
        // A negative multiplier makes the endpoint positive, requiring
        // strict inequality. Double quotient and remainder to obtain
        // another bit of precision without representing 2^128.
        let limit = 1u128 << log;
        let mut m = if d - r > limit || negative && d - r == limit {
            shift += 1;
            2 * q + u128::from(r * 2 >= d) + 1
        } else {
            q + 1
        };
        let reduce = shift.min(m.trailing_zeros());
        m >>= reduce;
        shift -= reduce;
        // A signed high multiply interprets the top multiplier bit as
        // negative. Add x to the high half in that case. For an unsigned
        // extra bit use floor((x+high)/2) without overflowing a word.
        let adjust = m >= 1u128 << (bits - u32::from(signed));
        Self {
            multiplier: (m & ((1u128 << bits) - 1)) as u64,
            shift: shift as u8 - u8::from(!signed && adjust),
            adjust,
            magnitude,
            negative,
            signed,
            word: bits == 32,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(bits: u32, signed: bool, divisor: u64, x: u64) {
        let top = 1i128 << bits;
        let signed_value = |u: u64| {
            let value = (u as i128) & (top - 1);
            if signed && value >= top / 2 {
                value - top
            } else {
                value
            }
        };
        let d = Reciprocal::compute(divisor, bits, signed, false);
        let x = signed_value(x);
        let mut hi = if signed {
            (x * signed_value(d.multiplier)) >> bits
        } else {
            ((x as u128 * d.multiplier as u128) >> bits) as i128
        };
        if d.adjust {
            hi = if signed { hi + x } else { hi + ((x - hi) >> 1) };
        }
        let q = (hi >> d.shift) + i128::from(x < 0);
        assert_eq!(q, x / (divisor as i128), "bits={bits} {d:?} x={x}");
        if signed {
            let d = Reciprocal::compute(divisor, bits, true, true);
            let mut hi = (x * signed_value(d.multiplier.wrapping_neg())) >> bits;
            if d.multiplier as i128 > top / 2 {
                hi -= x;
            }
            let q = (hi >> d.shift) + i128::from(hi < 0);
            assert_eq!(q, x / -(divisor as i128), "bits={bits} {d:?} x={x}");
        }
    }

    #[test]
    fn all_small_reciprocals_and_full_width_boundaries() {
        for signed in [true, false] {
            for bits in 3..=9 {
                for divisor in 3u64..1u64 << (bits - u32::from(signed)) {
                    if divisor.is_power_of_two() {
                        continue;
                    }
                    for x in 0..1u64 << bits {
                        check(bits, signed, divisor, x);
                    }
                }
            }
            for bits in [32, 64] {
                let bound = u64::MAX >> (64 - bits + u32::from(signed));
                let mut seed = 3u64;
                for i in 0..8192 {
                    seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
                    let d = (if i < 1024 { i } else { seed }) & bound;
                    if d <= 1 || d.is_power_of_two() {
                        continue;
                    }
                    let end = bound - bound % d;
                    for x in [
                        0,
                        1,
                        d - 1,
                        d,
                        d.wrapping_add(1),
                        end - 1,
                        end,
                        end.wrapping_add(1),
                        bound,
                        bound + u64::from(signed),
                        seed.rotate_left(27),
                    ] {
                        check(bits, signed, d, x);
                        check(bits, signed, d, x.wrapping_neg());
                    }
                }
            }
        }
    }
}
