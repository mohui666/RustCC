//! Merge information from compatible types (6.2.7). Keep parameter
//! names from the new declaration so a definition can see its own names.
use super::*;

impl Types {
    pub fn composite(&mut self, new: T, prior: T) -> T {
        self.merge(new, prior, &mut BTreeMap::new())
    }

    fn merge(&mut self, mut a: T, mut b: T, records: &mut BTreeMap<(T, T), T>) -> T {
        use Type::*;
        // Pointer and array nesting is unbounded by the host call stack.
        // Retain the best existing wrapper at each layer and rebuild only
        // where the merged element differs.
        let mut outer = Vec::new();
        let mut result = loop {
            if a == b {
                break a;
            }
            let (layer, x, y) = match (&self[a], &self[b]) {
                (Atomic(x), Atomic(y)) | (Ptr(x, _), Ptr(y, _)) => (a, *x, *y),
                (Array(x, 0), Array(y, _) | Vla(y, _)) | (Vla(x, _), Array(y, 1..)) => (b, *x, *y),
                (Array(x, _) | Vla(x, _), Array(y, _) | Vla(y, _)) => (a, *x, *y),
                (Function { .. }, Function { .. }) => {
                    let Function {
                        ret,
                        mut params,
                        varargs,
                        property,
                    } = self[a].clone()
                    else {
                        unreachable!()
                    };
                    let Function {
                        ret: s,
                        params: other,
                        property: prior,
                        ..
                    } = self[b].clone()
                    else {
                        unreachable!()
                    };
                    let r = self.merge(ret, s, records);
                    let mut changed = r != ret || property < prior;
                    for (p, q) in params.iter_mut().zip(other) {
                        let t = self.merge(p.ty, q.ty, records);
                        changed |= p.ty != t;
                        p.ty = t;
                    }
                    break if changed {
                        self.add(Function {
                            ret: r,
                            params,
                            varargs,
                            property: property.max(prior),
                        })
                    } else {
                        a
                    };
                }
                (Record { size: 0, .. }, Record { .. }) => break b,
                (Record { .. }, Record { size: 0, .. }) => break a,
                (Record { .. }, Record { .. }) => {
                    if let Some(&t) = records.get(&(a, b)) {
                        break t;
                    }
                    let mut merged = self[a].clone();
                    let Record {
                        fields, union, tag, ..
                    } = &mut merged
                    else {
                        unreachable!()
                    };
                    let Record { fields: other, .. } = self[b].clone() else {
                        unreachable!()
                    };
                    // Recursive pointers must refer to the merged type.
                    let id = self.add(Void);
                    records.insert((a, b), id);
                    if tag.is_empty() {
                        self.origins.insert(id, self.origin(a));
                    }
                    for (i, f) in fields.iter_mut().enumerate() {
                        let peer = if *union && self.different_units(a, b) {
                            // Unions from distinct units can order their members
                            // differently, including anonymous members.
                            other
                                .iter()
                                .find(|g| {
                                    if f.name.is_empty() {
                                        self.fields_match(f, g, false, &mut vec![(a, b)])
                                    } else {
                                        g.name == f.name
                                    }
                                })
                                .unwrap_or(&other[i])
                        } else {
                            &other[i]
                        };
                        f.ty = self.merge(f.ty, peer.ty, records);
                    }
                    self.entries[id] = merged;
                    break id;
                }
                (_, Enumeration { .. }) => break b,
                _ => break a,
            };
            outer.push(layer);
            a = x;
            b = y;
        };
        for layer in outer.into_iter().rev() {
            result = match self[layer] {
                Atomic(t) | Ptr(t, _) | Array(t, _) | Vla(t, _) if t == result => layer,
                Atomic(_) => self.atomic(result),
                Ptr(_, q) => self.pointer(result, q),
                Array(_, n) => self.add(Array(result, n)),
                Vla(_, slot) => self.add(Vla(result, slot)),
                _ => unreachable!(),
            };
        }
        result
    }
}
