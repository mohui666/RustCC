mod composite;
use super::ir::{K, Property};
use alloc::{collections::BTreeMap, string::String, vec, vec::Vec};
pub type T = usize;
pub const VOID: T = 0;
pub const BOOL: T = 1;
pub const CHAR: T = 2;
pub const SCHAR: T = 3;
pub const UCHAR: T = 4;
pub const SHORT: T = 5;
pub const USHORT: T = 6;
pub const INT: T = 7;
pub const UINT: T = 8;
pub const LONG: T = 9;
pub const ULONG: T = 10;
pub const LLONG: T = 11;
pub const ULLONG: T = 12;
pub const FLOAT: T = 13;
pub const DOUBLE: T = 14;
pub const LDOUBLE: T = 15;
pub const NULLPTR: T = 16;
pub const CFLOAT: T = 17;
pub const CDOUBLE: T = 18;
pub const CLDOUBLE: T = 19;

pub fn complex(t: T) -> bool {
    (CFLOAT..=CLDOUBLE).contains(&t)
}
pub fn component(t: T) -> T {
    if complex(t) { t - CFLOAT + FLOAT } else { t }
}
pub fn arithmetic(t: T) -> bool {
    integral(t) || (FLOAT..=LDOUBLE).contains(&t) || complex(t)
}
// Encode the precision in the ID. Even a very wide _BitInt does not
// allocate a type table entry, nor a pointer cache per smaller width.
const BIT_BASE: T = 1 << (ENUM_SHIFT - 1);
pub const MAX_PRECISION: usize = i32::MAX as usize;
pub fn bit_type(width: usize, unsigned: bool) -> T {
    BIT_BASE + 2 * (width - 1) + usize::from(unsigned)
}
pub fn precision(t: T) -> Option<usize> {
    (BIT_BASE..2 * BIT_BASE)
        .contains(&t)
        .then(|| 1 + (t - BIT_BASE) / 2)
}
pub fn wide(t: T) -> bool {
    precision(t).is_some_and(|n| n > 64)
}
// The low bits still index the type table. C23 enumerations carry the ID
// of their compatible integer type in the high byte so arithmetic and
// promotion do not require a type-table lookup.
const ENUM_SHIFT: u32 = usize::BITS - 8;
pub(super) fn type_index(t: T) -> usize {
    t & ((1 << ENUM_SHIFT) - 1)
}
pub fn underlying(t: T) -> T {
    let base = t >> ENUM_SHIFT;
    if base == 0 { t } else { base }
}
pub fn integral(t: T) -> bool {
    let t = underlying(t);
    (BOOL..=ULLONG).contains(&t) || precision(t).is_some()
}

#[derive(Debug, Clone, Copy)]
pub struct Bits {
    pub shift: u32,
    pub width: u32,
}
// Qualifiers of the outermost layer live on the declarator or expression.
// A pointer stores them for its immediate pointee. Atomic types use a
// distinct Type so loads and stores can select their required operations.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Qualifiers(u8);
impl Qualifiers {
    pub const NONE: Self = Self(0);
    pub const CONST: Self = Self(1);
    pub const VOLATILE: Self = Self(2);
    pub const RESTRICT: Self = Self(4);
    // Used only in aggregate summaries.
    const ATOMIC_MEMBER: Self = Self(8);
    pub fn of(word: &str) -> Self {
        match word {
            "const" => Self::CONST,
            "volatile" => Self::VOLATILE,
            "restrict" => Self::RESTRICT,
            _ => Self::NONE,
        }
    }
    pub fn contains(self, q: Self) -> bool {
        self.0 & q.0 == q.0
    }
    pub fn readonly(self) -> bool {
        self.contains(Self::CONST)
    }
    pub fn volatile(self) -> bool {
        self.contains(Self::VOLATILE)
    }
    pub fn freeze(self, frozen: bool) -> Self {
        if frozen { self | Self::CONST } else { self }
    }
    pub fn allows_constexpr(self) -> bool {
        self.0 & !Self::CONST.0 == 0
    }
}
impl core::ops::BitOr for Qualifiers {
    type Output = Self;
    fn bitor(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}
impl core::ops::BitOrAssign for Qualifiers {
    fn bitor_assign(&mut self, other: Self) {
        self.0 |= other.0;
    }
}

#[derive(Debug, Clone)]
pub struct Field {
    pub alignment: usize,
    pub deprecated: u32,
    pub qualifiers: Qualifiers,
    pub name: String,
    pub ty: T,
    pub offset: usize,
    pub bits: Option<Bits>,
}
#[derive(Debug, Clone)]
pub struct Param {
    pub register: bool,
    pub deprecated: u32,
    pub qualifiers: Qualifiers,
    pub name: String,
    pub ty: T,
}
#[derive(Debug, Clone)]
pub enum Type {
    Void,
    Scalar(K),
    Enumeration {
        tag: String,
        fixed: bool,
        members: BTreeMap<String, i64>,
    },
    Complex(T),
    Atomic(T),
    Ptr(T, Qualifiers),
    // Element type and frame slot holding the evaluated byte count.
    Vla(T, usize),
    Array(T, usize),
    Record {
        tag: String,
        fields: Vec<Field>,
        members: Qualifiers,
        size: usize,
        align: usize,
        union: bool,
    },
    Function {
        ret: T,
        params: Vec<Param>,
        varargs: bool,
        property: Property,
    },
}
// Each pointee can have one cached pointer type per qualification.
pub struct Types {
    pub entries: Vec<Type>,
    pointers: Vec<[T; 2]>,
    sparse_pointers: BTreeMap<(T, Qualifiers), T>,
    units: Vec<usize>,
    // A composite of two anonymous records carries the declaration identity
    // of the current unit. Its fields can still gain e.g. an array bound.
    origins: BTreeMap<T, T>,
}
impl Default for Types {
    fn default() -> Self {
        use Type::*;
        let entries = vec![
            Void,
            Scalar(K::U8),
            Scalar(K::I8),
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
            Scalar(K::D),
            Scalar(K::UL),
            Complex(FLOAT),
            Complex(DOUBLE),
            Complex(LDOUBLE),
        ];
        Self {
            sparse_pointers: BTreeMap::new(),
            entries,
            pointers: Vec::new(),
            units: Vec::new(),
            origins: BTreeMap::new(),
        }
    }
}
impl core::ops::Index<T> for Types {
    type Output = Type;
    fn index(&self, i: T) -> &Type {
        if let Some(n) = precision(i) {
            let base = match n {
                1..=8 => SCHAR,
                9..=16 => SHORT,
                17..=32 => INT,
                _ => LONG,
            };
            &self.entries[base + (i & 1)]
        } else {
            &self.entries[type_index(i)]
        }
    }
}
impl Types {
    // Remove types private to a compiled library body. A cached pointer
    // can have an older pointee, so retire it by its own ID, not the
    // pointee ID. The retained parts of the caches stay usable.
    pub fn discard_local_types(&mut self, start: usize) {
        for ty in self.entries.drain(start..) {
            if let Type::Ptr(t, q) = ty {
                if precision(t).is_some() || q.0 > 1 {
                    self.sparse_pointers.remove(&(t, q));
                } else {
                    self.pointers[type_index(t)][usize::from(q.0)] = 0;
                }
            }
        }
        self.pointers.truncate(start);
        self.origins.retain(|&id, _| id < start);
    }
    pub fn begin_unit(&mut self) {
        self.units.push(self.entries.len());
    }
    fn origin(&self, t: T) -> T {
        self.origins.get(&t).copied().unwrap_or(t)
    }
    fn different_units(&self, a: T, b: T) -> bool {
        let unit = |t| self.units.partition_point(|&start| start <= type_index(t));
        unit(a) != unit(b)
    }
    pub fn enumeration(&mut self, tag: String, base: T, fixed: bool) -> T {
        let i = self.add(Type::Enumeration {
            tag,
            fixed,
            members: BTreeMap::new(),
        });
        i | (base << ENUM_SHIFT)
    }
    pub fn finish_enum(&mut self, t: T, base: T, values: BTreeMap<String, i64>) -> T {
        let i = type_index(t);
        let Type::Enumeration { members, .. } = &mut self.entries[i] else {
            unreachable!()
        };
        *members = values;
        i | (base << ENUM_SHIFT)
    }
    pub fn add(&mut self, t: Type) -> T {
        let n = self.entries.len();
        self.entries.push(t);
        n
    }
    pub fn unqualified(&self, t: T) -> T {
        if let Type::Atomic(base) = self[t] {
            base
        } else {
            t
        }
    }
    pub fn atomic(&mut self, t: T) -> T {
        if let Type::Atomic(_) = self[t] {
            return t;
        }
        if let Some(i) = self
            .entries
            .iter()
            .position(|ty| matches!(*ty,Type::Atomic(a) if a==t))
        {
            return i;
        }
        self.add(Type::Atomic(t))
    }
    pub fn ptr(&mut self, t: T) -> T {
        self.pointer(t, Qualifiers::NONE)
    }
    pub fn pointer(&mut self, t: T, qualifiers: Qualifiers) -> T {
        if precision(t).is_some() || qualifiers.0 > 1 {
            if let Some(&id) = self.sparse_pointers.get(&(t, qualifiers)) {
                return id;
            }
            let id = self.add(Type::Ptr(t, qualifiers));
            self.sparse_pointers.insert((t, qualifiers), id);
            return id;
        }
        let index = usize::from(qualifiers.0);
        let i = type_index(t);
        if self.pointers.len() <= i {
            self.pointers.resize(i + 1, [0; 2]);
        }
        let existing = self.pointers[i][index];
        if existing != 0 {
            return existing;
        }
        let id = self.add(Type::Ptr(t, qualifiers));
        self.pointers[i][index] = id;
        id
    }
    pub fn pointee_qualifiers(&self, t: T) -> Qualifiers {
        match self[t] {
            Type::Ptr(_, q) => q,
            _ => Qualifiers::NONE,
        }
    }
    pub fn member_qualifiers(&self, mut t: T) -> Qualifiers {
        loop {
            match self[t] {
                Type::Atomic(_) => return Qualifiers::ATOMIC_MEMBER,
                Type::Array(elem, _) | Type::Vla(elem, _) => t = elem,
                Type::Record { members, .. } => return members,
                _ => return Qualifiers::NONE,
            }
        }
    }
    pub fn restrictable(&self, mut t: T) -> bool {
        loop {
            match self[t] {
                Type::Array(elem, _) | Type::Vla(elem, _) | Type::Atomic(elem) => t = elem,
                Type::Ptr(to, _) => return !self.function(to),
                _ => return false,
            }
        }
    }
    pub fn kind(&self, t: T) -> K {
        match self[underlying(self.unqualified(t))] {
            Type::Scalar(k) => k,
            _ => K::UL,
        }
    }
    pub fn size(&self, mut t: T) -> usize {
        let mut count = 1usize;
        let elem = loop {
            if let Some(bits) = precision(t)
                && bits > 64
            {
                break bits.div_ceil(64) * 8;
            }
            match self[t] {
                Type::Atomic(x) => t = x,
                Type::Complex(real) => break 2 * self.kind(real).size(),
                Type::Array(x, n) => {
                    count = count.saturating_mul(n);
                    t = x;
                }
                Type::Record { size, .. } => break size,
                Type::Void | Type::Function { .. } => return 0,
                _ => break self.kind(t).size(),
            }
        };
        count.saturating_mul(elem)
    }
    pub fn align(&self, mut t: T) -> usize {
        loop {
            match self[t] {
                Type::Atomic(x) | Type::Complex(x) | Type::Array(x, _) | Type::Vla(x, _) => t = x,
                Type::Record { align, .. } => return align,
                _ if wide(t) => return 8,
                _ => return self.size(t).max(1),
            }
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
    pub fn element(&self, t: T) -> Option<T> {
        match self[t] {
            Type::Ptr(x, _) | Type::Vla(x, _) | Type::Array(x, _) => Some(x),
            _ => None,
        }
    }
    pub fn variable(&self, mut t: T) -> bool {
        while let Type::Array(x, _) | Type::Ptr(x, _) | Type::Atomic(x) = self[t] {
            t = x;
        }
        matches!(self[t], Type::Vla(..))
    }
    pub fn function(&self, t: T) -> bool {
        matches!(self[t], Type::Function { .. })
    }
    // Anonymous structures and unions occupy one initializer position.
    // Selection by name descends through them and accumulates byte offsets.
    pub fn member(&self, t: T, name: &str) -> Option<(usize, Field)> {
        let mut pending = Vec::new();
        let mut node = Some((t, 0, None));
        while let Some((ty, offset, index)) = node {
            if let Type::Record { ref fields, .. } = self[ty] {
                for (i, f) in fields.iter().enumerate() {
                    if f.name == name {
                        let mut field = f.clone();
                        field.offset += offset;
                        return Some((index.unwrap_or(i), field));
                    }
                    if f.name.is_empty() {
                        pending.push((f.ty, offset + f.offset, Some(index.unwrap_or(i))));
                    }
                }
            }
            node = pending.pop();
        }
        None
    }
    pub fn indirect(&self, t: T) -> bool {
        complex(t) || wide(t) || self.record(t)
    }
    pub fn flexible(&self, t: T) -> bool {
        match &self[t] {
            Type::Record {
                fields,
                union: false,
                ..
            } => fields
                .last()
                .is_some_and(|f| matches!(self[f.ty], Type::Array(_, 0))),
            Type::Record {
                fields,
                union: true,
                ..
            } => fields.iter().any(|f| self.flexible(f.ty)),
            _ => false,
        }
    }
    pub fn record(&self, t: T) -> bool {
        matches!(self[t], Type::Record { .. })
    }
    pub fn compatible(&self, a: T, b: T) -> bool {
        self.compare(a, b, false, false, &mut Vec::new())
    }
    pub fn identical(&self, a: T, b: T) -> bool {
        self.compare(a, b, true, false, &mut Vec::new())
    }
    pub fn same_members(&self, left: &[Field], right: &[Field]) -> bool {
        left.len() == right.len()
            && left
                .iter()
                .zip(right)
                .all(|(x, y)| self.fields_match(x, y, true, &mut Vec::new()))
    }
    fn fields_match(&self, x: &Field, y: &Field, same: bool, path: &mut Vec<(T, T)>) -> bool {
        x.name == y.name
            && x.qualifiers == y.qualifiers
            && x.alignment == y.alignment
            && x.bits.map(|b| b.width) == y.bits.map(|b| b.width)
            && self.compare(x.ty, y.ty, same, x.name.is_empty(), path)
    }
    // 6.2.7 allows structural compatibility of tagged types. Redeclaring
    // the same tag in one scope instead requires identical member types.
    // Only active record pairs are assumed compatible for recursive links.
    fn compare(
        &self,
        mut a: T,
        mut b: T,
        same: bool,
        mut anonymous: bool,
        path: &mut Vec<(T, T)>,
    ) -> bool {
        loop {
            if a == b || !same && (underlying(a) == b || underlying(b) == a) {
                return true;
            }
            (a, b) = match (&self[a], &self[b]) {
                (Type::Atomic(x), Type::Atomic(y)) => (*x, *y),
                (Type::Ptr(x, q), Type::Ptr(y, r)) if q == r => (*x, *y),
                (Type::Array(x, _) | Type::Vla(x, _), Type::Vla(y, _))
                | (Type::Vla(x, _), Type::Array(y, _)) => (*x, *y),
                (Type::Array(x, n), Type::Array(y, m))
                    if n == m || !same && (*n == 0 || *m == 0) =>
                {
                    (*x, *y)
                }
                _ => break,
            };
            anonymous = false;
        }
        match (&self[a], &self[b]) {
            (
                Type::Function {
                    ret: r,
                    params: x,
                    varargs: v,
                    ..
                },
                Type::Function {
                    ret: s,
                    params: y,
                    varargs: w,
                    ..
                },
            ) => {
                v == w
                    && x.len() == y.len()
                    && self.compare(*r, *s, same, false, path)
                    && x.iter()
                        .zip(y)
                        .all(|(p, q)| self.compare(p.ty, q.ty, same, false, path))
            }
            (
                Type::Enumeration {
                    tag: x,
                    fixed: f,
                    members: m,
                },
                Type::Enumeration {
                    tag: y,
                    fixed: g,
                    members: n,
                },
            ) => {
                !same
                    && x == y
                    && (!x.is_empty() || self.different_units(a, b))
                    && f == g
                    && underlying(a) == underlying(b)
                    && (m.is_empty() || n.is_empty() || m == n)
            }
            (
                Type::Record {
                    tag: x,
                    union: u,
                    size: n,
                    fields: left,
                    align: i,
                    ..
                },
                Type::Record {
                    tag: y,
                    union: v,
                    size: m,
                    fields: right,
                    align: j,
                    ..
                },
            ) => {
                if x != y || u != v {
                    return false;
                }
                let separate = self.different_units(a, b);
                if !anonymous
                    && (same || x.is_empty() && !separate && self.origin(a) != self.origin(b))
                {
                    return false;
                }
                if *n == 0 || *m == 0 {
                    return separate && !x.is_empty();
                }
                if n != m || i != j || left.len() != right.len() {
                    return false;
                }
                if path.contains(&(a, b)) {
                    return true;
                }
                path.push((a, b));
                let matched = if *u && separate {
                    let mut used = vec![false; right.len()];
                    left.iter().all(|f| {
                        right.iter().enumerate().any(|(k, g)| {
                            if used[k] || !self.fields_match(f, g, same, path) {
                                return false;
                            }
                            used[k] = true;
                            true
                        })
                    })
                } else {
                    left.iter()
                        .zip(right)
                        .all(|(f, g)| self.fields_match(f, g, same, path))
                };
                path.pop();
                matched
            }
            _ => false,
        }
    }
}
pub fn promote(t: T) -> T {
    let t = underlying(t);
    if (BOOL..INT).contains(&t) { INT } else { t }
}
pub fn common(a: T, b: T) -> T {
    let (a, b) = (underlying(a), underlying(b));
    if complex(a) || complex(b) {
        return common(component(a), component(b)) - FLOAT + CFLOAT;
    }
    if precision(a).is_some() || precision(b).is_some() {
        let a = promote(a);
        let b = promote(b);
        let rank = |t| match t {
            FLOAT | DOUBLE | LDOUBLE => usize::MAX - (LDOUBLE - t),
            INT | UINT => 65,
            LONG | ULONG | LLONG | ULLONG => 129,
            _ => 2 * precision(t).unwrap_or(0),
        };
        let (higher, lower) = if rank(a) > rank(b) {
            (a, b)
        } else if rank(a) == rank(b) {
            return a.max(b);
        } else {
            (b, a)
        };
        // A higher-ranked signed standard type of the same width
        // cannot represent the unsigned bit-precise operand.
        if matches!(higher, INT | LONG | LLONG) && lower & 1 != 0 && rank(higher) == rank(lower) + 1
        {
            return higher + 1;
        }
        return higher;
    }
    if matches!((a, b), (ULONG, LLONG) | (LLONG, ULONG)) {
        ULLONG
    } else {
        promote(a).max(promote(b))
    }
}
