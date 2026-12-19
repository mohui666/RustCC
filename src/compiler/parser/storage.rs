//! Keep finished library bodies compact while the guest parser still owns
//! the full symbol and type tables. Common operations take one byte and
//! later dictionary pages add a byte index. Rare literals can stay in place.
use super::*;

// The last byte names a common operation, a dictionary page, or a literal.
// Put the index before the page so decoding can walk backwards in place.
const COMMON: usize = 224;
const PAGE: usize = u8::MAX as usize + 1;
const LITERAL: u8 = u8::MAX;

#[derive(Default)]
pub(super) struct Storage {
    pages: Vec<Vec<Op>>,
    bodies: Vec<(usize, usize, Vec<u8>)>,
}

impl Storage {
    fn encode(&mut self, op: Op, codes: &mut Vec<u8>) -> bool {
        for (page, entries) in self.pages.iter().enumerate() {
            if let Some(i) = entries.iter().position(|x| *x == op) {
                Self::index(codes, page, i);
                return false;
            }
        }
        let full = match self.pages.as_slice() {
            [] => true,
            [common] => common.len() == COMMON,
            [.., page] => page.len() == PAGE,
        };
        if full {
            if self.pages.len() == PAGE - COMMON {
                codes.push(LITERAL);
                return true;
            }
            let count = if self.pages.is_empty() { COMMON } else { PAGE };
            self.pages.push(Vec::with_capacity(count));
        }
        let page = self.pages.len() - 1;
        Self::index(codes, page, self.pages[page].len());
        self.pages[page].push(op);
        false
    }

    fn index(codes: &mut Vec<u8>, page: usize, i: usize) {
        codes.push(i as u8);
        if page != 0 {
            codes.push((COMMON + page - 1) as u8);
        }
    }
    pub fn save(&mut self, id: usize, ops: &mut Vec<Op>) {
        let len = ops.len();
        let mut codes = Vec::with_capacity(len);
        ops.retain(|op| self.encode(*op, &mut codes));
        ops.shrink_to_fit();
        codes.shrink_to_fit();
        self.bodies.push((id, len, codes));
    }
    pub fn restore(self, funcs: &mut [Function]) {
        for (id, len, mut codes) in self.bodies.into_iter().rev() {
            let ops = &mut funcs[id].ops;
            let mut n = ops.len();
            ops.reserve_exact(len - n);
            ops.resize(len, Pop);
            for i in (0..len).rev() {
                let code = codes.pop().unwrap();
                ops[i] = if code == LITERAL {
                    n -= 1;
                    ops[n]
                } else if (code as usize) < COMMON {
                    self.pages[0][code as usize]
                } else {
                    self.pages[code as usize - COMMON + 1][codes.pop().unwrap() as usize]
                };
            }
            debug_assert_eq!(n, 0);
            debug_assert!(codes.is_empty());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_code_and_literal_order_across_bodies() {
        let mut functions = [
            Function::default(),
            Function::default(),
            Function::default(),
        ];
        let mut storage = Storage::default();
        let initial = [Local(8, K::I), Kst(-1), Bin(B::Add, K::I), Ret];
        functions[2].ops.extend(initial);
        storage.save(2, &mut functions[2].ops);
        assert!(functions[2].ops.is_empty());
        // Cross every page boundary and force escapes for unique operands.
        let mixed: Vec<_> = (0..(PAGE as i64 * (PAGE - COMMON) as i64 / 2 + 1))
            .flat_map(|i| [Kst(i), Ret, Kst(i64::MIN + i)])
            .collect();
        functions[0].ops.extend_from_slice(&mixed);
        storage.save(0, &mut functions[0].ops);
        assert!(!functions[0].ops.is_empty());
        storage.restore(&mut functions);
        assert_eq!(functions[0].ops, mixed);
        assert_eq!(functions[2].ops, initial);
    }
}
