//! Constant expressions in conditional directives and #embed parameters.
//! Signed and unsigned types behave as intmax_t and uintmax_t. Even an
//! unevaluated operand must parse and can change the type of a conditional.
use super::*;

#[derive(Clone, Copy)]
pub(super) struct Integer {
    pub bits: u64,
    pub unsigned: bool,
}
impl Integer {
    fn signed(n: i64) -> Self {
        Self {
            bits: n as u64,
            unsigned: false,
        }
    }
    fn literal(word: &Word) -> Result<Self> {
        let s = word.s.as_str();
        if let Some((prefix, _)) = s.split_once('\'')
            && matches!(prefix, "" | "L" | "u8" | "u" | "U")
        {
            let n = character(s, word.at)?;
            return Ok(Self {
                bits: n as u64,
                unsigned: prefix.starts_with(['u', 'U']),
            });
        }
        if s.starts_with('"') || s.contains('"') {
            return Err(error(word.at, "string literal in #if"));
        }
        if ident(s) {
            return Ok(Self::signed(i64::from(s == "true")));
        }
        let unsigned = s.contains(['u', 'U']);
        let stripped = s.strip_suffix(['u', 'U']).unwrap_or(s);
        let precise = stripped
            .strip_suffix("wb")
            .or_else(|| stripped.strip_suffix("WB"));
        let bits = if let Some(digits) = precise {
            let raw = digits.strip_suffix(['u', 'U']).unwrap_or(digits);
            if raw.len() + 2 + usize::from(unsigned) != s.len()
                || raw.ends_with(['u', 'U', 'l', 'L'])
            {
                return Err(error(word.at, "invalid bit-precise suffix"));
            }
            number(raw)
        } else {
            number(s)
        }
        .ok_or_else(|| error(word.at, "invalid integer in #if"))?;
        let large = bits > i64::MAX as u64;
        if large && !unsigned && (!s.starts_with('0') || precise.is_some()) {
            return Err(error(word.at, "integer out of range in #if"));
        }
        Ok(Self {
            bits,
            unsigned: unsigned || large,
        })
    }
    fn binary(self, op: &Word, rhs: Self, active: bool) -> Result<Self> {
        let (x, y) = (self.bits, rhs.bits);
        let (a, b) = (x as i64, y as i64);
        let unsigned = self.unsigned || rhs.unsigned;
        let overflow = || error(op.at, "signed overflow in #if");
        let truth = |v| Ok(Self::signed(i64::from(v)));
        let less = if unsigned { x < y } else { a < b };
        let bits = match op.s.as_str() {
            "==" => return truth(x == y),
            "!=" => return truth(x != y),
            "<" => return truth(less),
            ">" => return truth(!less && x != y),
            "<=" => return truth(less || x == y),
            ">=" => return truth(!less),
            "&&" => return truth(x != 0 && y != 0),
            "||" => return truth(x != 0 || y != 0),
            "<<" | ">>" => {
                if !active {
                    return Ok(self);
                }
                if y >= 64 {
                    return Err(error(op.at, "invalid shift count in #if"));
                }
                let bits = if op.s == "<<" {
                    if !self.unsigned && (a < 0 || x > (i64::MAX as u64 >> y)) {
                        return Err(overflow());
                    }
                    x << y
                } else if self.unsigned {
                    x >> y
                } else {
                    (a >> y) as u64
                };
                return Ok(Self { bits, ..self });
            }
            "," if !active => return Ok(rhs),
            "," => return Err(error(op.at, "comma in constant expression")),
            _ if !active => 0,
            "/" | "%" if y == 0 => return Err(error(op.at, "division by zero in #if")),
            "+" if unsigned => x.wrapping_add(y),
            "-" if unsigned => x.wrapping_sub(y),
            "*" if unsigned => x.wrapping_mul(y),
            "/" if unsigned => x / y,
            "%" if unsigned => x % y,
            "+" => a.checked_add(b).ok_or_else(overflow)? as u64,
            "-" => a.checked_sub(b).ok_or_else(overflow)? as u64,
            "*" => a.checked_mul(b).ok_or_else(overflow)? as u64,
            "/" => a.checked_div(b).ok_or_else(overflow)? as u64,
            "%" => a.checked_rem(b).ok_or_else(overflow)? as u64,
            "&" => x & y,
            "|" => x | y,
            "^" => x ^ y,
            _ => return Err(error(op.at, "bad operator in #if")),
        };
        Ok(Self { bits, unsigned })
    }
}

struct Parser<'a>(&'a [Word], usize);
pub(super) fn evaluate(words: &[Word]) -> Result<Integer> {
    let mut expr = Parser(words, 0);
    let v = expr.parse(0, 0, true)?;
    if let Some(extra) = words.get(expr.1) {
        return Err(error(extra.at, "invalid #if expression"));
    }
    Ok(v)
}
impl Parser<'_> {
    fn parse(&mut self, min: u8, depth: usize, active: bool) -> Result<Integer> {
        if depth > 256 {
            return Err(error(0, "#if nesting too deep"));
        }
        let word = self
            .0
            .get(self.1)
            .ok_or_else(|| error(0, "incomplete #if"))?;
        self.1 += 1;
        let mut a = match word.s.as_str() {
            "(" => {
                let v = self.parse(0, depth + 1, active)?;
                self.require(")")?;
                v
            }
            "-" | "+" | "!" | "~" => {
                let v = self.parse(13, depth + 1, active)?;
                match word.s.as_str() {
                    "-" if active && !v.unsigned && v.bits == 1 << 63 => {
                        return Err(error(word.at, "signed overflow in #if"));
                    }
                    "-" => Integer {
                        bits: v.bits.wrapping_neg(),
                        ..v
                    },
                    "!" => Integer::signed(i64::from(v.bits == 0)),
                    "~" => Integer { bits: !v.bits, ..v },
                    _ => v,
                }
            }
            _ => Integer::literal(word)?,
        };
        while let Some(op) = self.0.get(self.1) {
            let p = if op.s == "," { 1 } else { precedence(&op.s) };
            if p == 0 || p < min {
                break;
            }
            self.1 += 1;
            if op.s == "?" {
                let yes = self.parse(0, depth + 1, active && a.bits != 0)?;
                self.require(":")?;
                let no = self.parse(p, depth + 1, active && a.bits == 0)?;
                a = Integer {
                    bits: if a.bits != 0 { yes.bits } else { no.bits },
                    unsigned: yes.unsigned || no.unsigned,
                };
                continue;
            }
            let run = active
                && match op.s.as_str() {
                    "&&" => a.bits != 0,
                    "||" => a.bits == 0,
                    _ => true,
                };
            let b = self.parse(p + 1, depth + 1, run)?;
            a = a.binary(op, b, active)?;
        }
        Ok(a)
    }
    fn require(&mut self, s: &str) -> Result<()> {
        if !self.0.get(self.1).is_some_and(|w| w.s == s) {
            return Err(error(0, "incomplete #if"));
        }
        self.1 += 1;
        Ok(())
    }
}
