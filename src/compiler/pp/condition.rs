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

// Each pending operator records the precedence and evaluation state of
// its enclosing expression. Inactive branches still supply their type.
enum Pending<'a> {
    Group,
    Unary(&'a Word),
    Binary(Integer, &'a Word),
    Then(bool),
    Else(bool, Integer),
}
pub(super) fn evaluate(words: &[Word]) -> Result<Integer> {
    use Pending::*;
    let mut input = words.iter().peekable();
    let missing = || error(words.last().map_or(0, |w| w.at), "incomplete #if");
    let mut stack = Vec::new();
    let (mut min, mut active) = (0, true);
    'operand: loop {
        let word = input.next().ok_or_else(missing)?;
        let mut value = match word.s.as_str() {
            "(" => {
                stack.push((min, active, Group));
                min = 0;
                continue;
            }
            "-" | "+" | "!" | "~" => {
                stack.push((min, active, Unary(word)));
                min = 13;
                continue;
            }
            _ => Integer::literal(word)?,
        };
        loop {
            if let Some(&op) = input.peek() {
                let p = if op.s == "," { 1 } else { precedence(&op.s) };
                if p != 0 && p >= min {
                    input.next();
                    let yes = value.bits != 0;
                    if op.s == "?" {
                        stack.push((min, active, Then(yes)));
                        min = 0;
                        active &= yes;
                    } else {
                        stack.push((min, active, Binary(value, op)));
                        min = p + 1;
                        active &= match op.s.as_str() {
                            "&&" => yes,
                            "||" => !yes,
                            _ => true,
                        };
                    }
                    continue 'operand;
                }
            }
            let Some((outer, run, action)) = stack.pop() else {
                if let Some(extra) = input.next() {
                    return Err(error(extra.at, "invalid #if expression"));
                }
                return Ok(value);
            };
            (min, active) = (outer, run);
            match action {
                Group => {
                    if !input.next().is_some_and(|w| w.s == ")") {
                        return Err(missing());
                    }
                }
                Unary(op) => match op.s.as_str() {
                    "-" if active && !value.unsigned && value.bits == 1 << 63 => {
                        return Err(error(op.at, "signed overflow in #if"));
                    }
                    "-" => value.bits = value.bits.wrapping_neg(),
                    "!" => value = Integer::signed(i64::from(value.bits == 0)),
                    "~" => value.bits = !value.bits,
                    _ => {}
                },
                Binary(left, op) => value = left.binary(op, value, active)?,
                Then(yes) => {
                    if !input.next().is_some_and(|w| w.s == ":") {
                        return Err(missing());
                    }
                    stack.push((min, active, Else(yes, value)));
                    min = precedence("?");
                    active &= !yes;
                    continue 'operand;
                }
                Else(yes, then) => {
                    value.unsigned |= then.unsigned;
                    if yes {
                        value.bits = then.bits;
                    }
                }
            }
        }
    }
}
