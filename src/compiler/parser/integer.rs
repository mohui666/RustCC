//! Integer constant expressions with more than one evaluation word.
//! The evaluator uses 64-bit limbs independently of the portable C runtime.
//! A signed descriptor is minus the precision. Padding is sign-extended.
use super::*;
use alloc::vec;
use core::cmp::Ordering;

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub(super) struct Integer(pub Vec<u64>);

pub(super) enum BitResult {
    Integer(Integer),
    Count(i64),
}

impl Integer {
    pub fn literal(s: &str) -> Option<Self> {
        let (radix, text) = if s.starts_with("0x") || s.starts_with("0X") {
            (16, &s[2..])
        } else if s.starts_with("0b") || s.starts_with("0B") {
            (2, &s[2..])
        } else if s.starts_with('0') {
            (8, s)
        } else {
            (10, s)
        };
        if text.is_empty() {
            return None;
        }
        if radix != 10 {
            let n = match radix {
                2 => 1,
                8 => 3,
                _ => 4,
            };
            let mut words = vec![0u64; (n * text.len()).div_ceil(64)];
            for (i, c) in text.bytes().rev().enumerate() {
                let d = u64::from((c as char).to_digit(radix)?);
                let (at, k) = (i * n / 64, i * n % 64);
                words[at] |= d << k;
                if k + n > 64 {
                    words[at + 1] |= d >> (64 - k);
                }
            }
            while words.len() > 1 && words.last() == Some(&0) {
                words.pop();
            }
            return Some(Self(words));
        }
        // 10^19 fits in a word. Consume up to nineteen digits per pass.
        let mut words = vec![0u64];
        for group in text.as_bytes().chunks(19) {
            let mut carry = core::str::from_utf8(group).ok()?.parse::<u64>().ok()? as u128;
            let scale = u128::from(10u64.pow(group.len() as u32));
            for word in &mut words {
                carry += u128::from(*word) * scale;
                *word = carry as u64;
                carry >>= 64;
            }
            if carry != 0 {
                words.push(carry as u64);
            }
        }
        Some(Self(words))
    }
    pub fn bit_len(&self) -> usize {
        self.0
            .iter()
            .rposition(|&x| x != 0)
            .map_or(0, |i| 64 * i + 64 - self.0[i].leading_zeros() as usize)
    }
    fn trailing(&self) -> usize {
        self.0
            .iter()
            .position(|&x| x != 0)
            .map_or(0, |i| 64 * i + self.0[i].trailing_zeros() as usize)
    }
    pub fn low(&self) -> i64 {
        self.0[0] as i64
    }
    fn bit(&self, i: usize) -> bool {
        (self.0[i / 64] >> (i % 64)) & 1 != 0
    }
    pub fn negative(&self, ty: i64) -> bool {
        ty < 0 && self.0.last().is_some_and(|&v| v >> 63 != 0)
    }
    fn negate(&mut self) {
        let mut carry = true;
        for word in &mut self.0 {
            (*word, carry) = (!*word).overflowing_add(u64::from(carry));
        }
    }
    fn magnitude(&self, ty: i64) -> Self {
        let mut v = self.clone();
        if self.negative(ty) {
            v.negate();
        }
        v
    }
    pub fn resize(mut self, from: i64, to: i64) -> Self {
        let bits = to.unsigned_abs() as usize;
        let sign = if self.negative(from) { u64::MAX } else { 0 };
        self.0.resize(bits.div_ceil(64), sign);
        let top = self.0.last_mut().unwrap();
        let shift = bits.wrapping_neg() & 63;
        *top = if to < 0 {
            ((*top << shift) as i64 >> shift) as u64
        } else {
            *top << shift >> shift
        };
        self
    }
    pub fn fits(&self, from: i64, to: i64) -> bool {
        let neg = self.negative(from);
        if neg && to > 0 {
            return false;
        }
        let bits = to.unsigned_abs() as usize;
        let last = if neg { u64::MAX } else { 0 };
        let n = self.0.iter().rposition(|&v| v != last).map_or(0, |i| {
            i * 64 + 64 - (self.0[i] ^ last).leading_zeros() as usize
        });
        n + usize::from(to < 0) <= bits
    }
    pub fn cmp_signed(&self, b: &Self, ty: i64) -> i64 {
        let order = if self.negative(ty) != b.negative(ty) {
            self.negative(ty).cmp(&b.negative(ty)).reverse()
        } else {
            self.0.iter().rev().cmp(b.0.iter().rev())
        };
        match order {
            Ordering::Less => -1,
            Ordering::Equal => 0,
            Ordering::Greater => 1,
        }
    }
    fn shift(&self, n: usize, right: bool, neg: bool) -> Self {
        let mut out = vec![0; self.0.len()];
        let q = n / 64;
        let r = n % 64;
        let get = |i: usize| {
            self.0
                .get(i)
                .copied()
                .unwrap_or(if neg { u64::MAX } else { 0 })
        };
        for (i, word) in out.iter_mut().enumerate() {
            if right {
                *word = get(i + q) >> r;
                if r != 0 {
                    *word |= get(i + q + 1) << (64 - r);
                }
            } else if i >= q {
                *word = self.0[i - q] << r;
                if r != 0 && i > q {
                    *word |= self.0[i - q - 1] >> (64 - r);
                }
            }
        }
        Self(out)
    }
    fn add(&mut self, b: &Self, sub: bool) {
        let mut carry = sub as u128;
        for (x, y) in self.0.iter_mut().zip(&b.0) {
            carry += *x as u128 + (if sub { !*y } else { *y }) as u128;
            *x = carry as u64;
            carry >>= 64;
        }
    }
    fn product(&self, b: &Self, len: usize) -> Self {
        let mut out = vec![0u64; len];
        for (i, &x) in self.0.iter().enumerate() {
            if x == 0 {
                continue;
            }
            let mut carry = 0u128;
            for (j, word) in out[i..].iter_mut().enumerate() {
                let y = b.0.get(j).copied().unwrap_or(0);
                carry += x as u128 * y as u128 + *word as u128;
                *word = carry as u64;
                carry >>= 64;
                if j >= b.0.len() && carry == 0 {
                    break;
                }
            }
        }
        Self(out)
    }
    // Divide magnitudes in base 2^64. Only the active limbs participate.
    // A normalized divisor lets the leading pair bound the next digit.
    fn div_rem(mut self, b: &Self, rem: bool) -> Option<Self> {
        let width = b.bit_len();
        if width == 0 {
            return None;
        }
        let mut q = Self(vec![0; self.0.len()]);
        let used = self.bit_len().div_ceil(64);
        let m = width.div_ceil(64);
        if used < m {
            return Some(if rem { self } else { q });
        }
        if m == 1 {
            let divisor = u128::from(b.0[0]);
            let mut carry = 0u128;
            for i in (0..used).rev() {
                let pair = carry << 64 | u128::from(self.0[i]);
                q.0[i] = (pair / divisor) as u64;
                carry = pair % divisor;
            }
            if rem {
                q.0.fill(0);
                q.0[0] = carry as u64;
            }
            return Some(q);
        }
        let shift = width.wrapping_neg() & 63;
        self.0.push(0);
        let mut x = self.shift(shift, false, false);
        let y = b.shift(shift, false, false);
        let top = u128::from(y.0[m - 1]);
        for j in (0..=used - m).rev() {
            let window = &mut x.0[j..=j + m];
            let pair = u128::from(window[m]) << 64 | u128::from(window[m - 1]);
            let mut digit = (pair / top).min(u128::from(u64::MAX));
            let mut r = pair - digit * top;
            while r <= u128::from(u64::MAX)
                && digit * u128::from(y.0[m - 2]) > (r << 64 | u128::from(window[m - 2]))
            {
                digit -= 1;
                r += top;
            }
            let mut borrow = 0;
            for (word, &den) in window.iter_mut().zip(&y.0[..m]) {
                let p = digit * u128::from(den) + borrow;
                let (v, underflow) = word.overflowing_sub(p as u64);
                *word = v;
                borrow = (p >> 64) + u128::from(underflow);
            }
            // A negative trial remainder needs exactly one add-back.
            if u128::from(window[m]) < borrow {
                digit -= 1;
                let mut carry = 0;
                for (word, &den) in window.iter_mut().zip(&y.0[..m]) {
                    carry += u128::from(*word) + u128::from(den);
                    *word = carry as u64;
                    carry >>= 64;
                }
            }
            q.0[j] = digit as u64;
        }
        if rem {
            x.0.pop();
            x.0[m..].fill(0);
            Some(x.shift(shift, true, false))
        } else {
            Some(q)
        }
    }
    pub fn calculate(&self, b: Option<&Self>, count: i64, ty: i64, op: i64) -> Option<Self> {
        let mut v = self.clone();
        let neg = self.negative(ty);
        let bits = ty.unsigned_abs() as usize;
        match op {
            0 | 1 => {
                let b = b?;
                v.add(b, op == 1);
                if ty < 0 && (neg == b.negative(ty)) == (op == 0) && v.bit(bits - 1) != neg {
                    return None;
                }
            }
            2..=4 => {
                let b = b?;
                let x = self.magnitude(ty);
                let y = b.magnitude(ty);
                if op == 4 && neg && b.negative(ty) && x.bit_len() == bits && y.bit_len() == 1 {
                    return None;
                }
                let negative = neg ^ (op != 4 && b.negative(ty));
                v = if op == 2 {
                    x.product(&y, self.0.len() * if ty < 0 { 2 } else { 1 })
                } else {
                    x.div_rem(&y, op == 4)?
                };
                if ty < 0 {
                    let len = v.bit_len();
                    if len > bits || len == bits && !(negative && v.trailing() == bits - 1) {
                        return None;
                    }
                }
                if negative {
                    v.negate();
                }
            }
            5..=7 => {
                for (x, y) in v.0.iter_mut().zip(&b?.0) {
                    *x = match op {
                        5 => *x & *y,
                        6 => *x | *y,
                        _ => *x ^ *y,
                    };
                }
            }
            8 | 9 => {
                if count as usize >= bits {
                    return None;
                }
                if op == 8 && ty < 0 && (neg || self.bit_len() + count as usize >= bits) {
                    return None;
                }
                v = self.shift(count as usize, op == 9, neg);
            }
            10 => {
                if neg && self.trailing() == bits - 1 {
                    return None;
                }
                v.negate();
            }
            11 => {
                for x in &mut v.0 {
                    *x = !*x;
                }
            }
            _ => return None,
        }
        Some(v.resize(ty, ty))
    }
    pub fn from_real(raw: u64, to: i64) -> Option<Self> {
        let exp = ((raw >> 52) & 2047) as i32 - 1023;
        if exp < 0 {
            return Some(Self(vec![0]).resize(1, to));
        }
        if exp >= 1024 || i64::from(exp) >= to.abs() {
            return None;
        }
        let mantissa = (raw & ((1 << 52) - 1)) | (1 << 52);
        let mut value = Self(vec![mantissa]).resize(64, to);
        value = value.shift((exp - 52).unsigned_abs() as usize, exp < 52, false);
        let negative = raw >> 63 != 0;
        if to > 0 && negative
            || to < 0
                && i64::from(exp) == -to - 1
                && (!negative || value.trailing() != exp as usize)
        {
            return None;
        }
        if negative {
            value.negate();
        }
        Some(value.resize(to, to))
    }
    pub fn real(&self, from: i64, p: usize) -> (i64, bool) {
        let a = self.magnitude(from);
        let len = a.bit_len();
        if len == 0 {
            return (0, true);
        }
        let skip = len.saturating_sub(p);
        let mut sig = a.shift(skip, true, false).0[0] << p.saturating_sub(len);
        let mut exp = len - 1;
        let sign = u64::from(self.negative(from)) << if p == 24 { 31 } else { 63 };
        let trailing = a.trailing();
        if skip != 0 && a.bit(skip - 1) && (trailing < skip - 1 || sig & 1 != 0) {
            sig += 1;
            if sig >> p != 0 {
                sig >>= 1;
                exp += 1;
            }
        }
        let bias = if p == 24 { 127 } else { 1023 };
        let value = if exp > bias {
            ((bias * 2 + 1) as u64) << (p - 1)
        } else {
            (((exp + bias - 1) as u64) << (p - 1)) + sig
        };
        ((value | sign) as i64, exp <= bias && trailing >= skip)
    }
    pub fn bits_op(&self, ty: i64, op: i64) -> Option<BitResult> {
        let width = ty as usize;
        let mut v = self.clone();
        if matches!(op, 1 | 3 | 4 | 6 | 8) {
            v = v.calculate(None, 0, ty, 11)?;
        }
        let ones: usize = v.0.iter().map(|x| x.count_ones() as usize).sum();
        let len = v.bit_len();
        let n = match op {
            0..=7 if len == 0 => {
                if op < 4 {
                    width
                } else {
                    0
                }
            }
            0..=7 => {
                (if op & 2 == 0 {
                    width - len
                } else {
                    v.trailing()
                }) + usize::from(op >= 4)
            }
            8 | 9 => ones,
            10 => usize::from(ones == 1),
            11 => len,
            12 | 13 => {
                let mut out = Self(vec![0; self.0.len()]);
                if op == 13 || len != 0 {
                    let i = if op == 12 || ones == 1 { len - 1 } else { len };
                    if i < width {
                        out.0[i / 64] = 1u64 << (i % 64);
                    }
                }
                return Some(BitResult::Integer(out));
            }
            _ => return None,
        };
        Some(BitResult::Count(n as i64))
    }
}
