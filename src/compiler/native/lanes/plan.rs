//! Local dataflow for one vector block. Common reads and identical
//! expressions share a value. Order operations by dependency depth so
//! independent uses can retire before a destructive multiply-accumulate.
use super::*;

pub const ACC: u8 = 127;
pub const CONSTANT: u8 = 128;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Term {
    Read(u8),
    Splat(u8),
    Acc,
    Binary(B, u8, u8),
    Shift(B, K, u8, u8),
    MultiplyAdd(B, u8, u8, u8),
}

use Term::*;
impl Term {
    fn map(self, mut f: impl FnMut(u8) -> u8) -> Term {
        match self {
            Binary(b, x, y) => Binary(b, f(x), f(y)),
            Shift(b, k, n, x) => Shift(b, k, n, f(x)),
            MultiplyAdd(b, z, x, y) => MultiplyAdd(b, f(z), f(x), f(y)),
            _ => self,
        }
    }
}

pub struct Plan {
    pub temps: u8,
    pub code: Vec<(u8, Term)>,
    pub result: u8,
}

impl Lanes {
    pub fn plan(&self, mla: bool) -> Option<Plan> {
        let mut nodes = self.terms.clone();
        let mut remaining = vec![0u16; nodes.len()];
        for t in &nodes {
            t.map(|x| {
                remaining[x as usize] += 1;
                x
            });
        }
        let mut order = Vec::new();
        let mut height = vec![0u8; nodes.len()];
        for i in 0..nodes.len() {
            // Only reassociate integer products. A shared multiply
            // remains separate so all consumers reuse its result.
            if mla
                && !self.element.real()
                && let Binary(b @ (B::Add | B::Sub), x, y) = nodes[i]
            {
                for (z, m) in [(x, y), (y, x)] {
                    if remaining[m as usize] == 1
                        && let Binary(B::Mul, l, r) = nodes[m as usize]
                    {
                        nodes[i] = MultiplyAdd(b, z, l, r);
                        remaining[m as usize] = 0;
                        break;
                    }
                    if b == B::Sub {
                        break;
                    }
                }
            }
            let mut h = 0;
            nodes[i].map(|x| {
                h = h.max(height[x as usize] + 1);
                x
            });
            height[i] = h;
            order.push((h, matches!(nodes[i], MultiplyAdd(..)), i));
        }
        order.sort_unstable();
        let mut p = Plan {
            temps: 0,
            code: Vec::new(),
            result: 0,
        };
        let mut regs = vec![0u8; nodes.len()];
        let mut live = 0u64;
        for (_, _, i) in order {
            if remaining[i] == 0 && i != self.output as usize {
                continue;
            }
            let t = nodes[i].map(|v| {
                let s = v as usize;
                let r = regs[s];
                remaining[s] -= 1;
                if remaining[s] == 0 && r < ACC {
                    live &= !(1 << r);
                }
                r
            });
            let r = match t {
                Splat(id) => CONSTANT + id,
                Acc => ACC,
                op => {
                    // Both SSE2 and integer MLA overwrite the first
                    // operand. If it is still live, copy to a free register
                    // that cannot overlap the other inputs.
                    let bit = |r: u8| if r < ACC { 1u64 << r } else { 0 };
                    let (first, avoid) = match op {
                        Binary(_, x, y) => (x, bit(y)),
                        Shift(_, _, _, x) => (x, 0),
                        MultiplyAdd(_, z, x, y) => (z, bit(x) | bit(y)),
                        _ => (CONSTANT, 0),
                    };
                    let r = if first == ACC || (first < ACC && live & bit(first) == 0) {
                        first
                    } else {
                        (live | avoid).trailing_ones() as u8
                    };
                    if r != ACC {
                        if r >= 20 {
                            return None;
                        }
                        live |= bit(r);
                        p.temps = p.temps.max(r + 1);
                    }
                    p.code.push((r, op));
                    r
                }
            };
            regs[i] = r;
        }
        p.result = regs[self.output as usize];
        Some(p)
    }
}
