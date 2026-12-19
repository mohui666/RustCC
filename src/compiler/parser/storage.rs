//! Keep finished library bodies small while the guest parser still owns
//! the full symbol and type tables. Repeated operations take one byte.
//! A literal escape leaves the original operation in the function itself.
use super::*;

#[derive(Default)]
pub(super) struct Storage {
    dictionary: Vec<Op>,
    bodies: Vec<(usize, Vec<u8>)>,
}

impl Storage {
    pub fn save(&mut self, id: usize, ops: &mut Vec<Op>) {
        let mut codes = Vec::with_capacity(ops.len());
        ops.retain(|op| {
            let code = self
                .dictionary
                .iter()
                .position(|x| x == op)
                .unwrap_or_else(|| {
                    let next = self.dictionary.len();
                    if next < u8::MAX as usize {
                        self.dictionary.push(*op);
                    }
                    next
                });
            codes.push(code as u8);
            code == u8::MAX as usize
        });
        ops.shrink_to_fit();
        self.bodies.push((id, codes));
    }

    pub fn restore(self, funcs: &mut [Function]) {
        for (id, codes) in self.bodies.into_iter().rev() {
            let ops = &mut funcs[id].ops;
            let mut n = ops.len();
            // Expand backwards so an unread literal can never be overwritten.
            ops.resize(codes.len(), Pop);
            for (i, code) in codes.into_iter().enumerate().rev() {
                ops[i] = if code == u8::MAX {
                    n -= 1;
                    ops[n]
                } else {
                    self.dictionary[code as usize]
                };
            }
            debug_assert_eq!(n, 0);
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
        let mixed: Vec<_> = (0..512)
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
