use super::ir::K;
use alloc::{string::String, vec, vec::Vec};
pub type T = usize;
pub const VOID: T = 0;
pub const BOOL: T = 1;
pub const CHAR: T = 2;
pub const UCHAR: T = 3;
pub const SHORT: T = 4;
pub const INT: T = 6;
pub const UINT: T = 7;
pub const LONG: T = 8;
pub const ULONG: T = 9;
pub const LLONG: T = 10;
pub const ULLONG: T = 11;
pub const FLOAT: T = 12;
pub const DOUBLE: T = 13;
pub const NULLPTR: T = 14;
#[derive(Debug, Clone, Copy)]
pub struct Bits {
    pub shift: u8,
    pub width: u8,
}
#[derive(Debug, Clone)]
pub struct Field {
    pub name: String,
    pub ty: T,
    pub offset: usize,
    pub bits: Option<Bits>,
}
#[derive(Debug, Clone)]
pub struct Param {
    pub name: String,
    pub ty: T,
}
#[derive(Debug, Clone)]
pub enum Type {
    Void,
    Scalar(K),
    Ptr(T, bool),
    Vla(T, usize),
    Array(T, usize),
    Record {
        tag: String,
        fields: Vec<Field>,
        size: usize,
        align: usize,
        union: bool,
    },
    Function {
        ret: T,
        params: Vec<Param>,
        varargs: bool,
        unspecified: bool,
    },
}
// Each pointee can have one cached pointer type per qualification.
pub struct Types {
    pub entries: Vec<Type>,
    pointers: Vec<[T; 2]>,
}
impl Default for Types {
    fn default() -> Self {
        use Type::*;
        Self {
            entries: vec![
                Void,
                Scalar(K::U8),
                Scalar(K::I8),
                Scalar(K::U8),
                Scalar(K::I16),
                Scalar(K::U16),
                Scalar(K::I),
                Scalar(K::U),
                Scalar(K::L),
                Scalar(K::UL),
                Scalar(K::L),
                Scalar(K::UL),
                Scalar(K::F),
                Scalar(K::D),
                Scalar(K::UL),
            ],
            pointers: Vec::new(),
        }
    }
}
impl core::ops::Index<T> for Types {
    type Output = Type;
    fn index(&self, i: T) -> &Type {
        &self.entries[i]
    }
}
impl Types {
    pub fn add(&mut self, t: Type) -> T {
        let n = self.entries.len();
        self.entries.push(t);
        n
    }
    pub fn ptr(&mut self, t: T) -> T {
        self.pointer(t, false)
    }
    pub fn pointer(&mut self, t: T, readonly: bool) -> T {
        let index = usize::from(readonly);
        if self.pointers.len() <= t {
            self.pointers.resize(t + 1, [0; 2]);
        }
        let existing = self.pointers[t][index];
        if existing != 0 {
            return existing;
        }
        let id = self.add(Type::Ptr(t, readonly));
        self.pointers[t][index] = id;
        id
    }
    pub fn kind(&self, t: T) -> K {
        match self[t] {
            Type::Scalar(k) => k,
            _ => K::UL,
        }
    }
    pub fn size(&self, t: T) -> usize {
        match self[t] {
            Type::Array(elem, n) => self.size(elem).saturating_mul(n),
            Type::Record { size, .. } => size,
            Type::Void | Type::Function { .. } => 0,
            _ => self.kind(t).size(),
        }
    }
    pub fn align(&self, t: T) -> usize {
        match self[t] {
            Type::Array(elem, _) => self.align(elem),
            Type::Record { align, .. } => align,
            _ => self.size(t).max(1),
        }
    }
    pub fn arity(&self, t: T) -> usize {
        match &self[t] {
            Type::Array(_, n) => *n,
            Type::Record { fields, union, .. } => {
                if *union {
                    1
                } else {
                    fields.len()
                }
            }
            _ => 1,
        }
    }
    pub fn leaves(&self, t: T) -> usize {
        match &self[t] {
            Type::Array(elem, n) => n.saturating_mul(self.leaves(*elem)),
            Type::Record { fields, .. } => fields
                .iter()
                .take(self.arity(t))
                .fold(0usize, |a, f| a.saturating_add(self.leaves(f.ty))),
            _ => 1,
        }
    }
    pub fn element(&self, t: T) -> Option<T> {
        match self[t] {
            Type::Ptr(x, _) | Type::Vla(x, _) | Type::Array(x, _) => Some(x),
            _ => None,
        }
    }
    pub fn function(&self, t: T) -> bool {
        matches!(self[t], Type::Function { .. })
    }
    pub fn record(&self, t: T) -> bool {
        matches!(self[t], Type::Record { .. })
    }
    pub fn compatible(&self, a: T, b: T) -> bool {
        if a == b {
            return true;
        }
        match (&self[a], &self[b]) {
            (Type::Ptr(x, _), Type::Ptr(y, _)) => {
                *x == VOID || *y == VOID || self.compatible(*x, *y)
            }
            (Type::Array(x, n), Type::Array(y, m)) => {
                (*n == 0 || *m == 0 || n == m) && self.compatible(*x, *y)
            }
            (
                Type::Function {
                    ret: r,
                    params: x,
                    varargs: v,
                    unspecified: u,
                },
                Type::Function {
                    ret: s,
                    params: y,
                    varargs: w,
                    unspecified: h,
                },
            ) => {
                self.compatible(*r, *s)
                    && (*u
                        || *h
                        || v == w
                            && x.len() == y.len()
                            && x.iter().zip(y).all(|(a, b)| self.compatible(a.ty, b.ty)))
            }
            (
                Type::Record {
                    tag: x,
                    union: u,
                    size: n,
                    ..
                },
                Type::Record {
                    tag: y,
                    union: v,
                    size: m,
                    ..
                },
            ) => !x.is_empty() && x == y && u == v && (*n == 0 || *m == 0 || n == m),
            _ => false,
        }
    }
}
pub fn promote(t: T) -> T {
    if (BOOL..INT).contains(&t) { INT } else { t }
}
pub fn common(a: T, b: T) -> T {
    if matches!((a, b), (ULONG, LLONG) | (LLONG, ULONG)) {
        ULLONG
    } else {
        promote(a).max(promote(b))
    }
}
