use super::*;
#[derive(PartialEq, Eq, Clone, Copy)]
enum Storage {
    Default,
    Automatic,
    Register,
    External,
    Internal,
    Alias,
    Thread,
    ThreadStatic,
    ThreadExtern,
}
#[derive(PartialEq, Eq)]
enum Declares {
    None,
    AnonymousRecord,
    TagOrEnumerators,
}
struct Specifiers {
    ty: T,
    storage: Storage,
    align: Option<usize>,
    frozen: bool,
    declares: Declares,
}
const INFER: T = usize::MAX;
const ATOMIC_INFER: T = usize::MAX - 1;
pub(super) struct Cast {
    pub ty: T,
    pub persistent: bool,
    pub thread: bool,
    pub register: bool,
    pub frozen: bool,
    pub alignment: Option<usize>,
}
pub(super) fn tls_header(alignment: usize) -> usize {
    // The three-word TLS header immediately precedes the main
    // object. Reserve one immutable initial image after it.
    24usize.next_multiple_of(alignment.max(8))
}
enum Derived {
    Pointer(Qualifiers, bool),
    Dynamic(Vec<Op>),
    Array(usize),
    Function(
        Vec<Param>,
        bool,
        Option<alloc::boxed::Box<(Function, bool)>>,
        Property,
    ),
}
impl Compiler {
    pub(super) fn is_type(&self) -> bool {
        matches!(
            self.s(),
            "_Atomic" | "_Bool" | "_Complex" | "_Thread_local" | "thread_local"
        ) || matches!(self.s(), "inline" | "restrict")
            || matches!(self.s(), "_Static_assert" | "_Noreturn" | "_Alignas")
            || matches!(
                self.s(),
                "bool"
                    | "static_assert"
                    | "__rcc_nullptr_t"
                    | "__rcc_import"
                    | "alignas"
                    | "typeof"
                    | "typeof_unqual"
                    | "constexpr"
                    | "_BitInt"
            )
            || matches!(
                self.s(),
                "void"
                    | "int"
                    | "signed"
                    | "unsigned"
                    | "short"
                    | "long"
                    | "char"
                    | "float"
                    | "double"
                    | "enum"
                    | "struct"
                    | "union"
                    | "const"
                    | "volatile"
                    | "static"
                    | "extern"
                    | "register"
                    | "auto"
                    | "typedef"
            )
            || matches!(
                self.lookup(self.s()),
                Some(Symbol {
                    loc: Loc::Alias,
                    ..
                })
            )
    }
    fn spec(&mut self) -> Result<Specifiers> {
        let mut attrs = Attrs::default();
        let out = self.spec_with(&mut attrs)?;
        attrs.check(0, self)?;
        Ok(out)
    }
    fn spec_with(&mut self, attrs: &mut Attrs) -> Result<Specifiers> {
        self.nested(|c| c.spec_inner(attrs))
    }
    fn spec_inner(&mut self, attrs: &mut Attrs) -> Result<Specifiers> {
        let mut declares = Declares::None;
        let mut frozen = false;
        let mut atomic = false;
        let mut thread = false;
        let mut is_complex = false;
        let mut width = None;
        let mut auto = false;
        let mut requested = None;
        let mut standalone = false;
        let mut qualifiers = Qualifiers::NONE;
        let mut storage = Storage::Default;
        let mut unsigned = false;
        let mut short = false;
        let mut long = false;
        let mut long_long = false;
        let mut base = None;
        let mut sign = false;
        loop {
            if base.is_some()
                && matches!(
                    self.s(),
                    "int"
                        | "char"
                        | "float"
                        | "double"
                        | "void"
                        | "enum"
                        | "struct"
                        | "union"
                        | "typeof"
                        | "typeof_unqual"
                        | "bool"
                        | "_Bool"
                        | "__rcc_nullptr_t"
                )
            {
                return Err(self.err("conflicting type specifiers"));
            }
            match self.s() {
                "typedef" | "static" | "extern" | "register" => {
                    if storage != Storage::Default {
                        return Err(self.err("conflicting storage-class specifiers"));
                    }
                    storage = match self.s() {
                        "typedef" => Storage::Alias,
                        "static" => Storage::Internal,
                        "extern" => Storage::External,
                        _ => Storage::Register,
                    };
                }
                "const" | "volatile" | "restrict" => qualifiers |= Qualifiers::of(self.s()),
                "_Atomic" if self.next() == "(" => {
                    if base.is_some() || sign || short || long {
                        return Err(self.err("conflicting atomic specifiers"));
                    }
                    self.i += 2;

                    let inner = self.type_name()?;
                    if self.qualifiers != Qualifiers::NONE
                        || matches!(self.types[inner], Type::Atomic(_))
                    {
                        return Err(self.err("atomic specifier requires an unqualified type"));
                    }
                    self.need(")")?;
                    standalone = true;
                    base = Some(self.atomic_type(inner)?);
                    continue;
                }
                "_Atomic" => {
                    atomic = true;
                }

                "thread_local" | "_Thread_local" => {
                    if thread {
                        return Err(self.err("duplicate thread_local"));
                    }
                    thread = true;
                }
                "auto" if auto => return Err(self.err("duplicate auto specifier")),
                "auto" => auto = true,
                "constexpr" => {
                    if frozen {
                        return Err(self.err("duplicate constexpr"));
                    }
                    frozen = true;
                }
                "signed" | "unsigned" => {
                    if sign {
                        return Err(self.err("duplicate sign"));
                    }
                    sign = true;
                    unsigned = self.s() == "unsigned";
                }
                "short" if short => return Err(self.err("duplicate short specifier")),
                "short" => short = true,
                "long" => {
                    if long_long {
                        return Err(self.err("too many long specifiers"));
                    }
                    long_long = long;

                    long = true;
                }
                "_Bool" => {
                    base = Some(BOOL);
                }
                "bool" => base = Some(BOOL),
                "__rcc_nullptr_t" => base = Some(NULLPTR),
                "inline" => attrs.mark(INLINE),
                "typeof" | "typeof_unqual" => {
                    standalone = true;
                    let keep = self.s() == "typeof";
                    self.i += 1;
                    self.need("(")?;

                    let t = if self.is_type() {
                        let ty = self.type_name()?;
                        if keep {
                            qualifiers |= self.qualifiers;
                        }
                        ty
                    } else {
                        let pos = self.f.ops.len();
                        let value = self.expr(0)?;
                        // A variably modified operand is evaluated once,
                        // including a pointer to a variable length array.
                        if self.types.variable(value.ty) {
                            self.discard_value(value)?;
                        } else {
                            self.f.ops.truncate(pos);
                        }
                        if value.bits.is_some() {
                            return Err(self.err("typeof on bit-field"));
                        }
                        if keep {
                            qualifiers |= value.qualifiers;
                        }
                        value.ty
                    };

                    self.need(")")?;
                    base = Some(if keep { t } else { self.types.unqualified(t) });
                    continue;
                }
                "_Alignas" | "alignas" => {
                    self.i += 1;
                    self.need("(")?;

                    let alignment = if self.is_type() {
                        let t = self.type_name()?;
                        self.types.align(t)
                    } else {
                        self.constant()? as usize
                    };

                    self.need(")")?;
                    if alignment != 0 && (!alignment.is_power_of_two() || alignment > MAX_ALIGN) {
                        return Err(self.err(
                            "unsupported alignment (expected a power of two no larger than 4096)",
                        ));
                    }
                    requested = Some(requested.unwrap_or(0).max(alignment));
                    continue;
                }
                "_Noreturn" => attrs.mark(SPEC_NORETURN),
                "_BitInt" => {
                    if base.is_some() || width.is_some() {
                        return Err(self.err("conflicting bit-precise type"));
                    }
                    self.i += 1;
                    self.need("(")?;
                    width = Some(self.constant()?);
                    self.need(")")?;
                    base = Some(INT);
                    continue;
                }
                "int" => base = Some(INT),
                "_Complex" => {
                    if is_complex {
                        return Err(self.err("duplicate _Complex specifier"));
                    }
                    is_complex = true;
                }
                "float" => base = Some(FLOAT),
                "double" => base = Some(DOUBLE),
                "void" => base = Some(VOID),
                "char" => base = Some(CHAR),
                "struct" | "union" | "enum" => {
                    base = Some(self.aggregate(&mut declares)?);

                    continue;
                }
                _ if base.is_none() && !short && !long && !sign => {
                    if let Some(Symbol {
                        ty,
                        loc: Loc::Alias,
                        qualifiers: q,
                        ..
                    }) = self.lookup(self.s())
                    {
                        if !self.marks.notes.is_empty() {
                            let name = self.s().to_owned();
                            self.use_name(self.at(), &name);
                        }
                        standalone = true;
                        base = Some(ty);
                        qualifiers |= q;
                    } else {
                        break;
                    }
                }
                _ => break,
            }
            self.i += 1;
        }
        // A typedef name, typeof or atomic specifier names the whole type,
        // even if it happens to denote int, double or char.
        if standalone && (sign || short || long || is_complex) {
            return Err(self.err("conflicting type specifiers"));
        }
        if let Some(t) = base
            && t != INT
            && ((sign && t != CHAR) || short || long && (t != DOUBLE || long_long))
        {
            return Err(self.err("invalid type specifiers"));
        }
        if base.is_none() && !sign && !short && !long {
            if auto {
                base = Some(INFER);
            } else {
                return Err(self.err("expected type specifier"));
            }
        }
        let ty = match base.unwrap_or(INT) {
            INT if let Some(n) = width => {
                if long
                    || short
                    || !(if unsigned { 1 } else { 2 }..=MAX_PRECISION as i64).contains(&n)
                {
                    return Err(self.err("invalid _BitInt width"));
                }
                bit_type(n as usize, unsigned)
            }
            INT if long && short => return Err(self.err("invalid integer type")),
            INT => {
                (if long_long {
                    LLONG
                } else if long {
                    LONG
                } else if short {
                    SHORT
                } else {
                    INT
                }) + usize::from(unsigned)
            }
            CHAR if unsigned => UCHAR,
            CHAR if sign => SCHAR,
            DOUBLE if long => LDOUBLE,
            t => t,
        };
        let ty = if is_complex {
            if !matches!(ty, FLOAT | DOUBLE | LDOUBLE) {
                return Err(self.err("_Complex requires float, double or long double"));
            }
            ty - FLOAT + CFLOAT
        } else {
            ty
        };
        let ty = if !atomic {
            ty
        } else if ty == INFER {
            ATOMIC_INFER
        } else {
            self.atomic_type(ty)?
        };
        if frozen && (thread || matches!(storage, Storage::Alias | Storage::External)) {
            return Err(self.err("invalid constexpr declaration"));
        }
        if auto {
            if storage == Storage::Alias {
                return Err(self.err("auto cannot appear with typedef"));
            }
            if !matches!(ty, INFER | ATOMIC_INFER) {
                if storage != Storage::Default || thread || frozen {
                    return Err(self.err("combined auto requires type inference"));
                }
                storage = Storage::Automatic;
            }
        }
        if requested.is_some() && matches!(storage, Storage::Alias | Storage::Register) {
            return Err(self.err("invalid alignment for declaration"));
        }
        if thread {
            storage = match storage {
                Storage::Default => Storage::Thread,
                Storage::Internal => Storage::ThreadStatic,
                Storage::External => Storage::ThreadExtern,
                _ => return Err(self.err("invalid thread_local storage")),
            };
        }
        let mut ty = ty;
        if self.s() == "[" && self.next() == "[" {
            let a = self.attributes()?;
            a.check(
                if !matches!(ty, INFER | ATOMIC_INFER) && self.types.function(ty) {
                    FUNCTION_TYPE
                } else {
                    0
                },
                self,
            )?;
            if a.has(FUNCTION_TYPE) {
                // Do not change another declaration sharing this typedef.
                let mut decorated = self.types[ty].clone();
                if let Type::Function { property, .. } = &mut decorated
                    && *property < a.property
                {
                    *property = a.property;
                    ty = self.types.add(decorated);
                }
            }
        }
        if qualifiers.contains(Qualifiers::RESTRICT)
            && !matches!(ty, INFER | ATOMIC_INFER)
            && !self.types.restrictable(ty)
        {
            return Err(self.err("restrict requires a pointer to an object type"));
        }
        self.qualifiers = qualifiers;
        Ok(Specifiers {
            ty,
            storage,
            align: requested,
            frozen,
            declares,
        })
    }
    fn atomic_type(&mut self, t: T) -> Result<T> {
        if matches!(
            self.types[t],
            Type::Array(..) | Type::Vla(..) | Type::Function { .. } | Type::Void
        ) || self.types.size(t) == 0
        {
            return Err(self.err("invalid atomic object type"));
        }
        Ok(self.types.atomic(t))
    }
    fn add_field_names(
        &self,
        names: &mut alloc::collections::BTreeSet<String>,
        name: &str,
        ty: T,
    ) -> Result<()> {
        if name.is_empty() {
            let Type::Record { fields, .. } = &self.types[ty] else {
                return Err(self.err("missing member declarator"));
            };
            for f in fields {
                self.add_field_names(names, &f.name, f.ty)?;
            }
        } else if !names.insert(name.to_owned()) {
            return Err(self.err("duplicate field"));
        }
        Ok(())
    }
    fn aggregate(&mut self, declares: &mut Declares) -> Result<T> {
        let union = self.s() == "union";
        let enumeration = self.s() == "enum";
        self.i += 1;
        let start = self.i;
        let attrs = self.attributes()?;
        let attributed = self.i != start;
        let at = self.at();
        let tag = if pp::ident(self.s()) {
            self.id()?
        } else {
            String::new()
        };
        let existing = self
            .scopes
            .iter()
            .rev()
            .find_map(|s| s.tags.get(&tag))
            .or_else(|| self.statics.tags.get(&tag))
            .or_else(|| self.runtime.then(|| self.builtins.tags.get(&tag)).flatten())
            .copied();
        if enumeration {
            let fixed = if self.eat(":") {
                if self.is_type() {
                    let Specifiers {
                        ty: t,
                        storage,
                        align,
                        frozen,
                        ..
                    } = self.spec()?;
                    if frozen
                        || !(BOOL..=ULLONG).contains(&t)
                        || storage != Storage::Default
                        || align.is_some()
                    {
                        return Err(self.err("invalid enum underlying type"));
                    }
                    Some(t)
                } else {
                    // A colon introducing an unnamed enumeration bit-field.
                    self.i -= 1;
                    None
                }
            } else {
                None
            };
            if fixed.is_some() || self.s() == "{" {
                *declares = Declares::TagOrEnumerators;
            }
            return self.enumeration(tag, existing, fixed, attrs, at);
        }
        let standalone = self.s() == ";";
        *declares = if tag.is_empty() {
            Declares::AnonymousRecord
        } else {
            Declares::TagOrEnumerators
        };
        if self.s() != "{" && !standalone && attributed {
            attrs.check(0, self)?;
            return Err(self.err("attribute sequence requires a record declaration or definition"));
        }
        if tag.is_empty() && self.s() != "{" {
            return Err(self.err("expected record tag or definition"));
        }
        let existing = if self.s() == "{" || standalone {
            self.scope().tags.get(&tag).copied()
        } else {
            existing
        };
        if let Some(t) = existing
            && !matches!(self.types[t],Type::Record{union:u,..} if u==union)
        {
            return Err(self.err("conflicting tag kind"));
        }
        attrs.check(
            if self.s() == "{" {
                NAMED | NODISCARD
            } else {
                NAMED
            },
            self,
        )?;
        if self.s() != "{"
            && let Some(t) = existing
        {
            if self.s() != ";" {
                attrs.check(0, self)?;
                if let Some(old) = self.marks.types.get(&t) {
                    self.deprecated(at, &tag, old.deprecated);
                }
            } else if attrs.deprecated != 0 {
                self.marks.types.entry(t).or_default().deprecated = attrs.deprecated;
            }
            return Ok(t);
        }
        let ty = if let Some(t) = existing {
            t
        } else {
            self.types.add(Type::Record {
                tag: tag.clone(),
                fields: Vec::new(),
                members: Qualifiers::NONE,
                size: 0,
                align: 1,
                union,
            })
        };
        if !tag.is_empty() {
            self.scope().tags.insert(tag.clone(), ty);
        }
        if attrs.deprecated != 0 || attrs.nodiscard != 0 {
            let old = self.marks.types.entry(ty).or_default();
            *old = old.merge(attrs);
        }
        if !self.eat("{") {
            return Ok(ty);
        }
        let context = self.marks.deprecated_context;
        self.marks.deprecated_context |= attrs.deprecated != 0;
        let mut size = 0usize;
        let mut align = 1usize;
        let mut fields = Vec::<Field>::new();
        let mut names = alloc::collections::BTreeSet::new();
        if self.s() == "}" {
            return Err(self.err("empty record definition"));
        }
        let mut flexible = false;
        let mut packed = 0usize;
        let mut unit = 0usize;
        while !self.eat("}") {
            if flexible {
                return Err(self.err("flexible array must be last"));
            }
            let fields_attrs = self.attributes()?;
            if !self.is_type() {
                return Err(self.err("expected field type"));
            }
            if self.s() == "_Static_assert" || self.s() == "static_assert" {
                fields_attrs.check(0, self)?;
                self.declare(false)?;
                continue;
            }
            let Specifiers {
                ty: base,
                storage,
                align: alignment_spec,
                frozen,
                declares,
            } = self.spec()?;
            let requested = alignment_spec.unwrap_or(0);
            let specified_record = declares == Declares::AnonymousRecord;
            if frozen || storage != Storage::Default {
                return Err(self.err("invalid member storage class"));
            }
            let qualifiers = self.qualifiers;
            loop {
                self.qualifiers = qualifiers;
                let (name, field, a) = self.declarator(base)?;
                let attributes = fields_attrs.merge(a);
                attributes.check(NAMED, self)?;
                if self.types.variable(field) {
                    return Err(self.err("variably modified member"));
                }
                if !union && self.types.flexible(field) {
                    return Err(self.err("member contains a flexible array"));
                }
                let bytes = self.types.size(field);
                flexible = matches!(self.types[field], Type::Array(_, 0))
                    && !union
                    && !names.is_empty()
                    && !name.is_empty()
                    && self.s() == ";";
                if bytes == 0 && !flexible || bytes > MAX_OFFSET {
                    return Err(self.err("invalid field size"));
                }
                let natural = self.types.align(field);
                if requested != 0 && requested < natural {
                    return Err(self.err("alignment weaker than natural alignment"));
                }
                let alignment = natural.max(requested);
                align = align.max(alignment);
                let mut off = if union {
                    0
                } else {
                    size.next_multiple_of(alignment)
                };
                let bits = if self.eat(":") {
                    let w = self.constant()?;
                    let width = precision(field).unwrap_or(if underlying(field) == BOOL {
                        1
                    } else {
                        bytes * 8
                    });
                    if !integral(field)
                        || w < 0
                        || w as usize > width
                        || w == 0 && !name.is_empty()
                        || alignment_spec.is_some()
                    {
                        return Err(self.err("invalid bit-field"));
                    }
                    // Adjacent bit-fields of equal storage size share one
                    // allocation unit, including signed and unsigned fields.
                    if unit != bytes || packed + w as usize > bytes * 8 || w == 0 || union {
                        packed = 0;
                    }
                    unit = bytes;
                    if packed > 0 {
                        off = size - unit;
                    } else if w == 0 && !union {
                        size = off;
                    }
                    let b = Bits {
                        shift: packed as u32,
                        width: w as u32,
                    };
                    packed = (packed + w as usize) % (bytes * 8);
                    Some(b)
                } else {
                    packed = 0;
                    None
                };
                if !bits.is_some_and(|b| b.width == 0) {
                    size = size.max(off + bytes);
                }
                if !name.is_empty() || bits.is_none() {
                    if name.is_empty()
                        && (!specified_record
                            || !matches!(&self.types[field],Type::Record{tag,..} if tag.is_empty()))
                    {
                        return Err(self.err("missing member declarator"));
                    }
                    self.add_field_names(&mut names, &name, field)?;
                    fields.push(Field {
                        alignment: requested,
                        deprecated: attributes.deprecated,
                        qualifiers: self.qualifiers,
                        name,
                        ty: field,
                        offset: off,
                        bits,
                    });
                }
                if !self.eat(",") {
                    break;
                }
            }
            self.need(";")?;
        }
        self.marks.deprecated_context = context;
        if let Type::Record {
            fields: old,
            size: original,
            ..
        } = &self.types[ty]
            && *original != 0
            && !self.types.same_members(old, &fields)
        {
            return Err(self.err("conflicting record definition"));
        }
        let members = fields.iter().fold(Qualifiers::NONE, |q, f| {
            q | f.qualifiers | self.types.member_qualifiers(f.ty)
        });
        self.types.entries[ty] = Type::Record {
            members,
            tag,
            fields,
            size: size.next_multiple_of(align),
            align,
            union,
        };
        Ok(ty)
    }

    // A parameter bound may use an earlier parameter. Reserve the ABI
    // argument slots first so temporary bounds never overlap later arguments.
    fn parameter_space(&self) -> usize {
        let mut depth = 0usize;
        let mut args = 1;
        for token in &self.ts[self.i..] {
            match token.s.as_str() {
                ")" if depth == 0 => break,
                "(" | "{" | "[" => depth += 1,
                ")" | "}" | "]" => depth = depth.saturating_sub(1),
                "," if depth == 0 => args += 1,
                _ => {}
            }
        }
        args * 8
    }

    fn derived(&mut self) -> Result<(String, Vec<Derived>, Attrs)> {
        self.nested(Self::derived_inner)
    }
    fn derived_inner(&mut self) -> Result<(String, Vec<Derived>, Attrs)> {
        let mut ptrs = Vec::new();
        let mut groups = Vec::new();
        loop {
            while self.eat("*") {
                self.attributes()?.check(0, self)?;
                let mut qualified = Qualifiers::NONE;
                let mut atomic = false;
                while matches!(self.s(), "const" | "volatile" | "restrict" | "_Atomic") {
                    atomic |= self.s() == "_Atomic";
                    qualified |= Qualifiers::of(self.s());
                    self.i += 1;
                }
                ptrs.push((qualified, atomic));
            }
            if self.s() == "("
                && !matches!(
                    self.next(),
                    ")" | "int"
                        | "void"
                        | "char"
                        | "double"
                        | "float"
                        | "long"
                        | "short"
                        | "unsigned"
                )
            {
                self.i += 1;
                groups.push(ptrs.len());
            } else {
                break;
            }
        }
        let (name, mut chain, attrs) = if pp::ident(self.s()) {
            let name = self.id()?;
            (name, Vec::new(), self.attributes()?)
        } else {
            (String::new(), Vec::new(), Attrs::default())
        };
        loop {
            loop {
                if self.s() == "[" && self.next() == "[" {
                    let a = self.attributes()?;
                    if let Some(Derived::Function(_, _, _, property)) = chain.last_mut() {
                        a.check(FUNCTION_TYPE, self)?;
                        *property = (*property).max(a.property);
                    } else {
                        a.check(0, self)?;
                    }
                }
                if self.eat("[") {
                    let mut bound = false;
                    let mut pointer_qualifiers = Qualifiers::NONE;
                    let mut pointer_atomic = false;
                    while matches!(
                        self.s(),
                        "const" | "volatile" | "restrict" | "static" | "_Atomic"
                    ) {
                        pointer_atomic |= self.s() == "_Atomic";
                        if !self.in_parameter || !chain.is_empty() {
                            return Err(
                                self.err("array qualifiers require outermost parameter dimension")
                            );
                        }
                        bound |= self.s() == "static";
                        pointer_qualifiers |= Qualifiers::of(self.s());
                        self.i += 1;
                    }
                    if bound && matches!(self.s(), "*" | "]") {
                        return Err(self.err("static parameter requires a bound"));
                    }
                    if self.in_parameter && self.s() == "*" && self.next() == "]" {
                        self.prototype_star = true;
                        self.i += 1;
                    }
                    let n = if self.eat("]") {
                        0
                    } else {
                        let start = self.i;
                        let mark = self.f.ops.len();
                        let n = match self.constant() {
                            Ok(n) => n,
                            Err(_) if !self.scopes.is_empty() => {
                                self.i = start;
                                self.f.ops.truncate(mark);
                                let expr = self.expr(1)?;
                                let ty = self.load(expr)?;
                                if !integral(ty) {
                                    return Err(self.err("array bound must be integral"));
                                }
                                if wide(ty) {
                                    self.wide_convert(ty, ULONG)?;
                                }
                                self.need("]")?;
                                if self.in_parameter && chain.is_empty() {
                                    // Only the outermost array is adjusted to a pointer.
                                    self.emit(Pop);
                                    chain
                                        .push(Derived::Pointer(pointer_qualifiers, pointer_atomic));
                                } else {
                                    chain.push(Derived::Dynamic(self.f.ops.split_off(mark)));
                                }
                                continue;
                            }
                            Err(e) => return Err(e),
                        };
                        self.need("]")?;
                        if n <= 0 {
                            return Err(self.err("array length out of range"));
                        }
                        n as usize
                    };
                    if self.in_parameter && chain.is_empty() {
                        chain.push(Derived::Pointer(pointer_qualifiers, pointer_atomic));
                    } else {
                        chain.push(Derived::Array(n));
                    }
                } else if self.eat("(") {
                    let outer = core::mem::take(&mut self.f);
                    let star = core::mem::take(&mut self.prototype_star);
                    self.f.frame = self.parameter_space();
                    self.scopes.push(Scope::default());
                    let mut params = Vec::new();
                    let mut va = false;
                    let empty = self.s() == ")";
                    if self.s() == "void" && self.next() == ")" {
                        self.i += 1;
                    } else if !empty {
                        loop {
                            if self.eat("...") {
                                va = true;
                                break;
                            }
                            let (name, ty, attrs, register) = {
                                let prefix = self.attributes()?;
                                let Specifiers {
                                    ty: b,
                                    storage,
                                    align,
                                    frozen,
                                    ..
                                } = self.spec()?;
                                if frozen
                                    || !matches!(storage, Storage::Default | Storage::Register)
                                    || align.is_some()
                                {
                                    return Err(self.err("invalid parameter specifier"));
                                }
                                let previous = core::mem::replace(&mut self.in_parameter, true);
                                let (name, ty, attrs) = self.declarator(b)?;
                                self.in_parameter = previous;
                                let attrs = prefix.merge(attrs);
                                attrs.check(NAMED, self)?;
                                (name, ty, attrs, storage == Storage::Register)
                            };
                            let ty = match self.types[ty] {
                                Type::Array(elem, _) => self
                                    .types
                                    .pointer(elem, core::mem::take(&mut self.qualifiers)),
                                Type::Function { .. } => self.types.ptr(ty),
                                _ => ty,
                            };
                            if ty == VOID {
                                if params.is_empty() && name.is_empty() && self.s() == ")" {
                                    break;
                                }
                                return Err(self.err("invalid void parameter"));
                            }
                            if !name.is_empty() {
                                self.mark_name(&name, attrs.deprecated);
                                self.bind(
                                    name.clone(),
                                    Symbol {
                                        register,
                                        ty,
                                        qualifiers: self.qualifiers,
                                        loc: Loc::Local((params.len() + 1) * 8),
                                    },
                                )?;
                            }
                            params.push(Param {
                                register,
                                deprecated: attrs.deprecated,
                                name,
                                ty,
                                qualifiers: self.qualifiers,
                            });
                            if !self.eat(",") {
                                break;
                            }
                        }
                    }
                    self.need(")")?;
                    self.scopes.pop();
                    let bounds = core::mem::replace(&mut self.f, outer);
                    let has_star = core::mem::replace(&mut self.prototype_star, star);
                    let init = (!bounds.ops.is_empty() || has_star)
                        .then(|| alloc::boxed::Box::new((bounds, has_star)));
                    chain.push(Derived::Function(params, va, init, Property::Ordinary));
                } else {
                    break;
                }
            }
            let group = groups.pop();
            // Pointers bind outside this group's array and function suffixes.
            for (q, atomic) in ptrs.drain(group.unwrap_or(0)..).rev() {
                chain.push(Derived::Pointer(q, atomic));
            }
            if group.is_none() {
                break;
            }
            self.need(")")?;
        }

        Ok((name, chain, attrs))
    }
    fn variable_array(&mut self, elem: T, code: Vec<Op>) -> Result<T> {
        if self.types.size(elem) == 0 || self.types.flexible(elem) {
            return Err(self.err("incomplete variable array element"));
        }
        let slot = self.slot(8)?;
        self.emit(Addr(slot));
        self.f.ops.extend(code);
        self.byte_count(elem);
        self.f.ops.extend([Bin(B::Mul, K::UL), Store(K::UL), Pop]);
        Ok(self.types.add(Type::Vla(elem, slot)))
    }

    fn declarator(&mut self, mut ty: T) -> Result<(String, T, Attrs)> {
        let mut qualifiers = core::mem::take(&mut self.qualifiers);
        if matches!(ty, INFER | ATOMIC_INFER) {
            return Err(self.err("auto requires an initialized object"));
        }
        let (name, chain, attrs) = self.derived()?;
        for item in chain.into_iter().rev() {
            ty = match item {
                Derived::Pointer(q, atomic) => {
                    if q.contains(Qualifiers::RESTRICT) && self.types.function(ty) {
                        return Err(self.err("restrict requires a pointer to an object type"));
                    }
                    let p = self
                        .types
                        .pointer(ty, core::mem::replace(&mut qualifiers, q));
                    if atomic { self.types.atomic(p) } else { p }
                }
                Derived::Dynamic(code) => self.variable_array(ty, code)?,
                Derived::Array(n) if n > 0 && matches!(self.types[ty], Type::Vla(..)) => {
                    self.variable_array(ty, alloc::vec![Kst(n as i64)])?
                }
                Derived::Array(n) => {
                    if self.types.function(ty)
                        || self.types.size(ty) == 0
                        || self.types.flexible(ty)
                    {
                        return Err(self.err("invalid array element type"));
                    }
                    self.types.add(Type::Array(ty, n))
                }
                Derived::Function(params, varargs, bounds, property) => {
                    if matches!(
                        self.types[ty],
                        Type::Array(..) | Type::Vla(..) | Type::Function { .. }
                    ) {
                        return Err(self.err("invalid function return type"));
                    }
                    let t = self.types.add(Type::Function {
                        ret: ty,
                        params,
                        varargs,
                        property,
                    });
                    if let Some(init) = bounds {
                        self.bounds.insert(t, *init);
                    }
                    t
                }
            };
        }
        self.qualifiers = qualifiers;
        Ok((name, ty, attrs))
    }
    pub(super) fn cast_type(&mut self) -> Result<Cast> {
        let Specifiers {
            ty: base,
            storage,
            align: alignment,
            frozen,
            ..
        } = self.spec()?;
        let (name, ty, attrs) = self.declarator(base)?;
        attrs.check(0, self)?;
        let register = storage == Storage::Register;
        let thread = matches!(storage, Storage::Thread | Storage::ThreadStatic);
        if !name.is_empty()
            || matches!(
                storage,
                Storage::External | Storage::Alias | Storage::Automatic | Storage::ThreadExtern
            )
            || register && self.scopes.is_empty()
            || storage == Storage::Thread && !self.scopes.is_empty()
            || alignment.is_some_and(|n| n != 0 && n < self.types.align(ty))
        {
            return Err(self.err("invalid compound literal type"));
        }
        Ok(Cast {
            ty,
            persistent: storage == Storage::Internal || thread,
            thread,
            register,
            frozen,
            alignment,
        })
    }
    pub(super) fn type_name(&mut self) -> Result<T> {
        let Specifiers {
            ty: base,
            storage,
            align,
            frozen,
            ..
        } = self.spec()?;
        if frozen || storage != Storage::Default || align.is_some() {
            return Err(self.err("invalid type name"));
        }
        let (name, ty, attrs) = self.declarator(base)?;
        attrs.check(0, self)?;
        if !name.is_empty() {
            return Err(self.err("identifier in type name"));
        }
        Ok(ty)
    }
    pub(super) fn prototype(&mut self, name: &str, ty: T, internal: bool) -> Result<usize> {
        if self
            .scope()
            .names
            .get(name)
            .is_some_and(|s| !matches!(s.loc, Loc::Function(_)))
        {
            return Err(self.err(&format!("conflicting declaration of {name}")));
        }
        let visible = self
            .lookup(name)
            .filter(|s| matches!(s.loc, Loc::Function(_)));
        let old = visible.or_else(|| {
            if internal {
                None
            } else {
                self.globals.names.get(name).copied()
            }
        });
        if let Some(s) = old {
            if let Loc::Function(id) = s.loc {
                if !self.types.compatible(s.ty, ty) {
                    return Err(self.err(&format!("conflicting declaration of {name}")));
                }
                let ty = if visible.is_some() {
                    self.types.composite(ty, s.ty)
                } else {
                    ty
                };
                self.scope().names.insert(name.into(), Symbol { ty, ..s });
                return Ok(id);
            }
            return Err(self.err(&format!("conflicting declaration of {name}")));
        }
        let id = self.module.funcs.len();
        self.module.funcs.push(Function {
            name: name.into(),
            ..Function::default()
        });
        let sym = Symbol {
            register: false,
            qualifiers: Qualifiers::NONE,
            ty,
            loc: Loc::Function(id),
        };
        if !internal {
            self.globals.names.insert(name.into(), sym);
        }
        // Linkage can outlive the block, visibility cannot.
        self.scope().names.insert(name.into(), sym);
        Ok(id)
    }
    pub(super) fn function(&mut self, id: usize, ty: T) -> Result<()> {
        if !self.parsing_inline() && !self.module.funcs[id].ops.is_empty() {
            return Err(self.err("duplicate function definition"));
        }
        let Type::Function {
            ret,
            params,
            varargs,
            ..
        } = self.types[ty].to_owned()
        else {
            return Err(self.err("expected function"));
        };
        if ret != VOID && self.types.size(ret) == 0 {
            return Err(self.err("function definition requires a complete return type"));
        }
        self.need("{")?;
        if self.parsing_inline() {
            self.f.name = self.module.funcs[id].name.clone();
        } else {
            self.f = core::mem::take(&mut self.module.funcs[id]);
        }
        self.func_name = None;
        self.ret = ret;
        self.f.params = params.iter().map(|p| self.types.kind(p.ty)).collect();
        self.f.variadic = varargs;
        self.f.returns_record = self.types.indirect(ret);
        self.f.runtime = self.runtime;
        self.fp.start_function();
        self.labels.clear();
        self.scopes.push(Scope::default());
        for arg in &params {
            if arg.name.is_empty() {
                self.slot(8)?;
                continue;
            }
            self.mark_name(&arg.name, arg.deprecated);
            let loc = Loc::Local(self.slot(8)?);
            self.bind(
                arg.name.to_owned(),
                Symbol {
                    register: arg.register,
                    ty: arg.ty,
                    loc,
                    qualifiers: arg.qualifiers,
                },
            )?;
        }
        let bounds = self.bounds.remove(&ty);
        if let Some((init, has_star)) = &bounds {
            if *has_star {
                return Err(self.err("star bound requires a prototype"));
            }
            self.f.frame = self.f.frame.max(init.frame);
            self.f.labels = init.labels;
        }
        for (i, p) in params.iter().enumerate() {
            if self.types.indirect(self.types.unqualified(p.ty)) {
                let n = self.types.size(p.ty);
                let temp = self.aligned_slot(n, self.types.align(p.ty))?;
                self.emit(Addr(temp));
                self.emit(Local((i + 1) * 8, K::UL));
                self.emit(Copy(n));
                self.emit(Pop);
                if let Some(sym) = self.scope().names.get_mut(&p.name) {
                    sym.loc = Loc::Local(temp);
                }
            }
        }
        if let Some((init, _)) = bounds {
            self.f.ops.extend(init.ops);
        }
        self.block()?;
        self.close_variable_scope();
        self.resolve_scopes()?;
        if let Some((name, _)) = self.labels.iter().find(|(_, (_, set))| !*set) {
            return Err(self.err(&format!("undefined label {name}")));
        }
        if !self.runtime
            && self
                .marks
                .functions
                .get(&id)
                .is_some_and(|a| a.has(NORETURN | SPEC_NORETURN))
            && self.may_return()
        {
            let at = self.ts[self.i - 1].at;
            self.module.warnings.push(error(
                at,
                format!("noreturn function '{}' can return", self.f.name),
            ));
        }
        self.f.ops.extend([Kst(0), Ret]);
        self.publish_function(id);
        self.scopes.pop();
        Ok(())
    }
    fn deduced(&mut self, base: T, p: &super::init::Pending) -> Result<T> {
        let mark = self.f.ops.len();
        let rhs = self.expr(1)?;
        let actual = self.load(rhs)?;
        let ty = if base == ATOMIC_INFER {
            self.atomic_type(actual)?
        } else {
            actual
        };
        if ty == VOID {
            return Err(self.err("invalid inferred type"));
        }
        if self.types.record(ty) && (p.object.is_some() || self.f.name.is_empty()) {
            self.record_value(p.start, Addr(p.slot()), 0, ty, rhs, p.object)?;
            return Ok(ty);
        }
        if let Some(index) = p.object {
            if complex(ty) {
                self.const_complex(mark, actual, ty, index, 0)?;
            } else {
                let n = self.const_scalar(mark, actual, ty, None)?;
                self.constants[index].insert(0, ty, None, n);
                self.emit(if wide(ty) { Global(n as usize) } else { Kst(n) });
            }
        } else {
            self.static_value(mark, actual)?;
        }
        self.store(place(ty))?;
        self.emit(Pop);
        Ok(ty)
    }
    fn infer_declarator(&mut self) -> Result<(String, T, Attrs)> {
        let mut groups = 0;
        while self.eat("(") {
            groups += 1;
        }
        let name = self.id()?;
        let attrs = self.attributes()?;
        for _ in 0..groups {
            self.need(")")?;
        }
        Ok((name, INFER, attrs))
    }
    fn pending_initializer(
        &mut self,
        name: &str,
        base: T,
        ty: T,
        persistent: bool,
        frozen: bool,
    ) -> Result<(T, super::init::Pending)> {
        let array = ty != INFER;
        if persistent {
            core::mem::swap(&mut self.f, &mut self.init);
        }
        let pending = self.pending(array, frozen);
        // An inferred identifier hides any outer definition during the
        // initializer. An explicitly typed array is already in scope.
        let sym = Symbol {
            ty: if array { ty } else { VOID },
            loc: if array {
                Loc::Local(pending.slot())
            } else {
                Loc::Inferring
            },
            qualifiers: self.qualifiers.freeze(frozen),
            register: false,
        };
        let old = self.scope().names.insert(name.to_owned(), sym);
        let result = if array {
            self.infer_array(ty, &pending)?
        } else {
            self.deduced(base, &pending)?
        };
        if let Some(prev) = old {
            self.scope().names.insert(name.to_owned(), prev);
        } else {
            self.scope().names.remove(name);
        }
        if persistent {
            core::mem::swap(&mut self.f, &mut self.init);
        }
        Ok((result, pending))
    }
    // A runtime declaration in a different translation unit carries linkage
    // but becomes visible in C only at its declaration or header inclusion.
    fn import_header(&mut self) -> Result<()> {
        let names = super::super::library::exports(self.s().trim_matches('"'))
            .ok_or_else(|| self.err("unknown library header"))?;
        self.i += 1;
        self.need(";")?;
        for name in names.split_whitespace() {
            if let Some(tag) = name.strip_prefix('$') {
                if let Some(&ty) = self.builtins.tags.get(tag)
                    && let Some(old) = self.scope().tags.insert(tag.into(), ty)
                    && old != ty
                {
                    return Err(self.err("conflicting tag in header"));
                }
            } else if let Some(&sym) = self
                .builtins
                .names
                .get(name)
                .or_else(|| self.globals.names.get(name))
                && let Some(old) = self.scope().names.insert(name.into(), sym)
                && (!self.types.compatible(old.ty, sym.ty)
                    || !matches!(
                        (old.loc, sym.loc),
                        (Loc::Alias, Loc::Alias) | (Loc::Function(_), Loc::Function(_))
                    ))
            {
                return Err(self.err(&format!("conflicting declaration of {name}")));
            }
        }
        Ok(())
    }
    pub(super) fn declare(&mut self, file: bool) -> Result<()> {
        let has_attrs = self.s() == "[" && self.next() == "[";
        let attrs = self.attributes()?;
        if has_attrs && self.eat(";") {
            return attrs.check(0, self);
        }
        self.declare_with(file, attrs)
    }
    pub(super) fn declare_with(&mut self, file: bool, attrs: Attrs) -> Result<()> {
        let old = self.marks.deprecated_context;
        self.marks.deprecated_context |= attrs.deprecated != 0;
        self.declaration(file, attrs)?;
        self.marks.deprecated_context = old;
        Ok(())
    }
    fn declaration(&mut self, file: bool, mut prefix: Attrs) -> Result<()> {
        if self.eat("__rcc_import") {
            prefix.check(0, self)?;
            return self.import_header();
        }
        if self.s() == "_Static_assert" || self.s() == "static_assert" {
            prefix.check(0, self)?;
            self.i += 1;
            self.need("(")?;
            let mark = self.f.ops.len();
            let e = self.expr(2)?;
            if !integral(e.ty) {
                return Err(self.err("expected integer constant expression"));
            }
            self.truth(e)?;
            let v = self.fold(mark)?;
            let message = if self.eat(",") {
                if self.string_type().is_none() {
                    return Err(self.err("expected assertion message"));
                }
                self.message_text()?
            } else {
                String::new()
            };
            self.need(")")?;
            self.need(";")?;
            if v == 0 {
                return Err(self.err(&format!("static assertion failed {message}")));
            }
            return Ok(());
        }
        let Specifiers {
            ty: base,
            mut storage,
            align: alignment_spec,
            frozen,
            declares,
        } = self.spec_with(&mut prefix)?;
        let requested = alignment_spec.unwrap_or(0);
        if file && matches!(storage, Storage::Automatic | Storage::Register) {
            return Err(self.err("invalid storage class at file scope"));
        }
        let thread = matches!(
            storage,
            Storage::Thread | Storage::ThreadStatic | Storage::ThreadExtern
        );
        storage = match storage {
            Storage::Thread if !file => {
                return Err(self.err("block thread_local requires static or extern"));
            }
            Storage::Thread => Storage::Default,
            Storage::ThreadStatic => Storage::Internal,
            Storage::ThreadExtern => Storage::External,
            other => other,
        };
        let inferred = matches!(base, INFER | ATOMIC_INFER);
        if inferred && !file && storage == Storage::External {
            return Err(self.err("block extern declaration cannot have an initializer"));
        }
        if frozen && file {
            storage = Storage::Internal;
        }
        if self.eat(";") {
            prefix.check(0, self)?;
            if inferred {
                return Err(self.err("auto requires an initialized object"));
            }
            if frozen {
                return Err(self.err("constexpr requires an initializer"));
            }
            if declares != Declares::TagOrEnumerators {
                return Err(self.err("declaration requires a declarator, tag or enumerator list"));
            }
            return Ok(());
        }
        let mut first = true;
        let qualifier = self.qualifiers;
        loop {
            self.qualifiers = qualifier;
            let (name, mut ty, a) = if inferred {
                self.infer_declarator()?
            } else {
                self.declarator(base)?
            };
            let attrs = prefix.merge(a);
            let mut pending = None;
            if inferred {
                self.need("=")?;
                let (actual, init) = self.pending_initializer(
                    &name,
                    base,
                    ty,
                    file || storage == Storage::Internal,
                    frozen,
                )?;
                ty = actual;
                pending = Some(init);
            }
            let func = self.types.function(ty) && storage != Storage::Alias;
            attrs.check(if func { FUNCTION } else { NAMED }, self)?;
            self.mark_name(&name, attrs.deprecated);
            if thread && (self.types.function(ty) || self.types.variable(ty)) {
                return Err(self.err("invalid thread_local type"));
            }
            let qualifiers = self.qualifiers.freeze(frozen);
            if inferred && qualifiers.contains(Qualifiers::RESTRICT) && !self.types.restrictable(ty)
            {
                return Err(self.err("restrict requires a pointer to an object type"));
            }
            if frozen
                && (!(qualifiers | self.types.member_qualifiers(ty)).allows_constexpr()
                    || self.types.variable(ty))
            {
                return Err(self.err("invalid constexpr declaration"));
            }
            if frozen
                && (self.types.function(ty)
                    || matches!(self.types[ty], Type::Vla(..))
                    || !inferred && self.s() != "=")
            {
                return Err(self.err("constexpr requires an initialized object"));
            }
            if func
                && (matches!(storage, Storage::Automatic | Storage::Register)
                    || !file && storage == Storage::Internal)
            {
                return Err(self.err("invalid storage class for function"));
            }
            if alignment_spec.is_some()
                && (self.types.function(ty) || requested != 0 && requested < self.types.align(ty))
            {
                return Err(self.err("invalid alignment for declaration"));
            }
            if name.is_empty() {
                return Err(self.err("missing declarator name"));
            }
            if self.types.variable(ty) {
                if file || storage == Storage::External {
                    return Err(
                        self.err("variably modified type requires block scope without linkage")
                    );
                }
                self.variable_scopes.push(VariableScope {
                    depth: self.scopes.len(),
                    start: self.f.ops.len(),
                    end: usize::MAX,
                    allocation: None,
                });
            }
            if storage == Storage::Alias {
                if let Some(old) = self.scope().names.get(&name).copied() {
                    if !matches!(old.loc, Loc::Alias)
                        || !self.types.identical(ty, old.ty)
                        || qualifiers != old.qualifiers
                        || self.types.variable(ty)
                    {
                        return Err(self.err("conflicting typedef"));
                    }
                } else {
                    self.bind(
                        name,
                        Symbol {
                            register: false,
                            qualifiers,
                            ty,
                            loc: Loc::Alias,
                        },
                    )?;
                }
            } else if self.types.function(ty) {
                if name == "main" && attrs.has(INLINE | SPEC_NORETURN) {
                    return Err(self.err("function specifier on main"));
                }
                let earlier = self
                    .lookup(&name)
                    .is_some_and(|s| matches!(s.loc, Loc::Function(_)));
                let id = self.prototype(&name, ty, storage == Storage::Internal)?;
                self.declare_function_linkage(
                    id,
                    &name,
                    file,
                    attrs.has(INLINE),
                    storage == Storage::External,
                )?;
                let marks = self.function_attrs(id, attrs, earlier)?;
                if file && self.s() == "{" {
                    if base == ty || !first {
                        return Err(
                            self.err("function definition requires a single function declarator")
                        );
                    }
                    self.marks.deprecated_context |= marks.deprecated != 0;
                    let composite = self.statics.names[&name].ty;
                    // Parameter initialization belongs to the definition. Its
                    // type may have acquired bounds from a prior prototype.
                    if ty != composite
                        && let Some(init) = self.bounds.remove(&ty)
                    {
                        self.bounds.insert(composite, init);
                    }
                    return self.function(id, composite);
                }
            } else {
                if !file && storage == Storage::Internal {
                    self.inline_static(qualifiers.readonly());
                }
                let mut initialized = inferred || self.eat("=");
                if initialized && storage == Storage::External && !file {
                    return Err(self.err("block extern declaration cannot have an initializer"));
                }
                // A visible bound is part of the new declaration before
                // its initializer. It permits partial and empty lists and
                // determines sizeof even inside the initializer itself.
                if file
                    && matches!(self.types[ty], Type::Array(_, 0))
                    && let Some(prior) = self.statics.names.get(&name)
                    && prior.loc.address().is_some()
                    && self.types.compatible(ty, prior.ty)
                {
                    ty = self.types.composite(ty, prior.ty);
                }
                if let Type::Array(_, 0) = self.types[ty] {
                    if initialized {
                        let (actual, init) = self.pending_initializer(
                            &name,
                            base,
                            ty,
                            file || storage == Storage::Internal,
                            frozen,
                        )?;
                        ty = actual;
                        pending = Some(init);
                    } else if !file && storage != Storage::External {
                        return Err(self.err("incomplete array"));
                    }
                }
                let n = self.types.size(ty);
                let alignment = requested.max(self.types.align(ty));
                let persistent = file || matches!(storage, Storage::External | Storage::Internal);
                if persistent {
                    self.module.zero_align = self.module.zero_align.max(alignment);
                }
                let loc = if let Type::Vla(_, bytes) = self.types[ty] {
                    if persistent || initialized && !(self.s() == "{" && self.next() == "}") {
                        return Err(self.err("invalid variable length array"));
                    }
                    let slot = self.slot(16)?;
                    self.variable_scopes.last_mut().unwrap().allocation = Some(slot);
                    self.emit(Local(bytes, K::UL));
                    if alignment > 8 {
                        self.emit(Immediate(B::Add, K::UL, (alignment - 8) as i32));
                    }
                    self.emit(StackAlloc(slot));
                    if initialized {
                        self.i += 2;
                        initialized = false;
                        self.emit(ZeroVla(slot));
                    }
                    Loc::Dynamic(slot, alignment)
                } else if !persistent {
                    Loc::Local(self.aligned_slot(n, alignment)?)
                } else if !file && storage == Storage::Internal {
                    if n == 0 {
                        return Err(self.err("incomplete static object"));
                    }
                    let loc = self.static_slot(n, alignment, thread)?;
                    if let Loc::Thread(pos) = loc {
                        self.tls.insert(pos, (n, alignment));
                    }
                    loc
                } else {
                    let sym = self.linked_object(
                        &name,
                        super::objects::Declaration {
                            ty,
                            qualifiers,
                            thread,
                            requested,
                            internal: storage == Storage::Internal,
                            external: storage == Storage::External,
                            initialized,
                        },
                    )?;
                    ty = sym.ty;
                    sym.loc
                };
                let sym = Symbol {
                    ty,
                    loc,
                    qualifiers,
                    register: storage == Storage::Register,
                };
                if file || storage == Storage::External {
                    if let Some(old) = self.scope().names.insert(name.clone(), sym)
                        && (old.loc.address().is_none() || old.loc.address() != sym.loc.address())
                    {
                        return Err(self.err("conflicting object declaration"));
                    }
                } else {
                    self.bind(name.clone(), sym)?;
                }
                if initialized {
                    if persistent {
                        core::mem::swap(&mut self.f, &mut self.init);
                    }
                    let addr = match loc {
                        Loc::Local(n) => Addr(n),
                        Loc::Global(n) | Loc::Thread(n) => Global(n),
                        _ => return Err(self.err("invalid object")),
                    };
                    let start = pending.as_ref().map_or(self.f.ops.len(), |p| p.start);
                    let object = if let Some(p) = pending {
                        p.resolve(self, addr, n)
                    } else {
                        if self.s() == "{" {
                            self.f.ops.extend([addr, Clear(n)]);
                        }
                        if frozen {
                            Some(self.initialize_const(ty, addr)?)
                        } else {
                            self.initialize(ty, addr)?;
                            None
                        }
                    };
                    if let Some(id) = object {
                        self.scope().names.get_mut(&name).unwrap().loc = Loc::Frozen(addr, id);
                    }
                    if persistent {
                        if matches!(loc, Loc::Global(_)) {
                            self.layout.initializers.push(start..self.f.ops.len());
                        }
                        core::mem::swap(&mut self.f, &mut self.init);
                    }
                }
            }
            if !self.eat(",") {
                break;
            }
            first = false;
            if inferred {
                return Err(self.err("auto inference requires exactly one declarator"));
            }
        }
        self.need(";")
    }
}
