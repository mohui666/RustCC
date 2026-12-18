use super::*;
#[derive(PartialEq, Eq, Clone, Copy)]
enum Storage {
    Auto,
    External,
    Internal,
    Alias,
}
enum Derived {
    Pointer,
    Dynamic(Vec<Op>),
    Array(usize),
    Function(Vec<Param>, bool, bool),
}
impl Compiler {
    pub(super) fn is_type(&self) -> bool {
        self.dialect.permits(Feature::Boolean) && self.s() == "_Bool"
            || self.dialect.standard.supports(Feature::InlineRestrict)
                && matches!(self.s(), "inline" | "restrict")
            || self.dialect.standard >= Standard::C11
                && matches!(self.s(), "_Static_assert" | "_Noreturn" | "_Alignas")
            || self.dialect.standard >= Standard::C23
                && matches!(
                    self.s(),
                    "bool"
                        | "static_assert"
                        | "__rcc_nullptr_t"
                        | "alignas"
                        | "typeof"
                        | "typeof_unqual"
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
    fn spec(&mut self) -> Result<(T, Storage, usize)> {
        let mut requested = 0;
        let mut readonly = false;
        let mut storage = Storage::Auto;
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
                    "int" | "char" | "float" | "double" | "void" | "enum" | "struct" | "union"
                )
            {
                return Err(self.err("conflicting type specifiers"));
            }
            match self.s() {
                "typedef" => storage = Storage::Alias,
                "static" => storage = Storage::Internal,
                "extern" => storage = Storage::External,
                "const" => readonly = true,
                "volatile" | "register" | "auto" => {}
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
                    if long {
                        self.feature(Feature::LongLong)?;
                    }
                    long = true;
                }
                "_Bool" if self.dialect.permits(Feature::Boolean) => {
                    self.feature(Feature::Boolean)?;
                    base = Some(BOOL);
                }
                "bool" if self.dialect.standard >= Standard::C23 => base = Some(BOOL),
                "__rcc_nullptr_t" if self.dialect.standard >= Standard::C23 => base = Some(NULLPTR),
                "inline" | "restrict"
                    if self.dialect.standard.supports(Feature::InlineRestrict) => {}
                "typeof" | "typeof_unqual" if self.dialect.standard.supports(Feature::Typeof) => {
                    self.i += 1;
                    self.need("(")?;
                    self.enter()?;
                    let t = if self.is_type() {
                        self.type_name()?
                    } else {
                        let pos = self.f.ops.len();
                        let value = self.expr(0)?;
                        self.f.ops.truncate(pos);
                        value.ty
                    };
                    self.depth -= 1;
                    self.need(")")?;
                    base = Some(t);
                    continue;
                }
                "_Alignas" | "alignas"
                    if self.dialect.standard.supports(Feature::Alignas)
                        && (self.s() == "_Alignas" || self.dialect.standard >= Standard::C23) =>
                {
                    self.i += 1;
                    self.need("(")?;
                    self.enter()?;
                    let alignment = if self.is_type() {
                        let t = self.type_name()?;
                        self.types.align(t)
                    } else {
                        self.constant()? as usize
                    };
                    self.depth -= 1;
                    self.need(")")?;
                    if !matches!(alignment, 0 | 1 | 2 | 4 | 8) {
                        return Err(self.err("unsupported alignment (maximum 8)"));
                    }
                    requested = requested.max(alignment);
                    continue;
                }
                "_Noreturn" if self.dialect.standard >= Standard::C11 => {}
                "int" => base = Some(INT),
                "float" => base = Some(FLOAT),
                "double" => base = Some(DOUBLE),
                "void" => base = Some(VOID),
                "char" => base = Some(CHAR),
                "struct" | "union" | "enum" => {
                    self.enter()?;
                    base = Some(self.aggregate()?);
                    self.depth -= 1;
                    continue;
                }
                _ if base.is_none() && !short && !long && !sign => {
                    if let Some(Symbol {
                        ty,
                        loc: Loc::Alias,
                    }) = self.lookup(self.s())
                    {
                        base = Some(ty);
                    } else {
                        break;
                    }
                }
                _ => break,
            }
            self.i += 1;
        }
        if let Some(t) = base
            && t != INT
            && ((sign && t != CHAR) || short || long && (t != DOUBLE || long_long))
        {
            return Err(self.err("invalid type specifiers"));
        }
        if base.is_none() && !sign && !short && !long {
            self.feature(Feature::ImplicitInt)?;
        }
        let ty = match base.unwrap_or(INT) {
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
            t => t,
        };
        self.readonly = readonly;
        Ok((ty, storage, requested))
    }
    fn aggregate(&mut self) -> Result<T> {
        let union = self.s() == "union";
        let enumeration = self.s() == "enum";
        self.i += 1;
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
            .or_else(|| self.globals.tags.get(&tag))
            .copied();
        if self.s() != "{"
            && let Some(t) = existing
        {
            return Ok(t);
        }
        let ty = if enumeration {
            UINT
        } else if let Some(&t) = self.scope().tags.get(&tag) {
            t
        } else {
            self.types.add(Type::Record {
                tag: tag.clone(),
                fields: Vec::new(),
                size: 0,
                align: 1,
                union,
            })
        };
        if !tag.is_empty() {
            self.scope().tags.insert(tag.clone(), ty);
        }
        if !self.eat("{") {
            return Ok(ty);
        }
        if enumeration {
            let mut n = 0;
            let mut unsigned = true;
            loop {
                let name = self.id()?;
                if self.eat("=") {
                    n = self.constant()?;
                }
                unsigned &= n >= 0;
                self.bind(
                    name,
                    Symbol {
                        ty: INT,
                        loc: Loc::Constant(n),
                    },
                )?;
                n = n.wrapping_add(1);
                if !self.eat(",") || self.s() == "}" {
                    break;
                }
            }
            self.need("}")?;
            let ty = if unsigned { UINT } else { INT };
            if !tag.is_empty() {
                self.scope().tags.insert(tag, ty);
            }
            return Ok(ty);
        }
        let mut size = 0usize;
        let mut align = 1usize;
        let mut fields = Vec::<Field>::new();
        let mut packed = 0usize;
        while !self.eat("}") {
            if !self.is_type() {
                return Err(self.err("expected field type"));
            }
            if self.s() == "_Static_assert"
                || self.dialect.standard >= Standard::C23 && self.s() == "static_assert"
            {
                self.declare(false)?;
                continue;
            }
            let (base, _, requested) = self.spec()?;
            loop {
                let (name, field) = self.declarator(base)?;
                let bytes = self.types.size(field);
                if bytes == 0 || bytes > 16 * 1024 * 1024 {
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
                    if !matches!(field, INT | UINT)
                        || !(0..=32).contains(&w)
                        || w == 0 && !name.is_empty()
                    {
                        return Err(self.err("invalid bit-field"));
                    }
                    if packed + w as usize > 32 || w == 0 || union {
                        packed = 0;
                    }
                    if packed > 0 {
                        off = size - 4;
                    }
                    let b = Bits {
                        shift: packed as u8,
                        width: w as u8,
                    };
                    packed = (packed + w as usize) % 32;
                    Some(b)
                } else {
                    packed = 0;
                    None
                };
                if !bits.is_some_and(|b| b.width == 0) {
                    size = size.max(off + bytes);
                }
                if !name.is_empty() {
                    if fields.iter().any(|f| f.name == name) {
                        return Err(self.err("duplicate field"));
                    }
                    fields.push(Field {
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
        self.types.entries[ty] = Type::Record {
            tag,
            fields,
            size: size.next_multiple_of(align),
            align,
            union,
        };
        Ok(ty)
    }

    fn derived(&mut self) -> Result<(String, Vec<Derived>)> {
        self.enter()?;
        let mut ptrs = 0;
        while self.eat("*") {
            ptrs += 1;
            while self.eat("const")
                || self.eat("volatile")
                || self.dialect.standard >= Standard::C99 && self.eat("restrict")
            {}
        }
        let (name, mut chain) = if self.s() == "("
            && !matches!(
                self.next(),
                ")" | "int" | "void" | "char" | "double" | "float" | "long" | "short" | "unsigned"
            ) {
            self.i += 1;
            let d = self.derived()?;
            self.need(")")?;
            d
        } else {
            (
                if pp::ident(self.s()) {
                    self.id()?
                } else {
                    String::new()
                },
                Vec::new(),
            )
        };
        loop {
            if self.eat("[") {
                let n = if self.eat("]") {
                    0
                } else {
                    let start = self.i;
                    let mark = self.f.ops.len();
                    let n = match self.constant() {
                        Ok(n) => n,
                        Err(_)
                            if self.dialect.permits(Feature::VariableArray)
                                && !self.scopes.is_empty() =>
                        {
                            self.feature(Feature::VariableArray)?;
                            self.i = start;
                            self.f.ops.truncate(mark);
                            let expr = self.expr(1)?;
                            let ty = self.load(expr)?;
                            if !(BOOL..=ULLONG).contains(&ty) {
                                return Err(self.err("array bound must be integral"));
                            }
                            self.need("]")?;
                            chain.push(Derived::Dynamic(self.f.ops.split_off(mark)));
                            continue;
                        }
                        Err(e) => return Err(e),
                    };
                    self.need("]")?;
                    if !(1..=16_777_216).contains(&n) {
                        return Err(self.err("array length out of range"));
                    }
                    n as usize
                };
                chain.push(Derived::Array(n));
            } else if self.eat("(") {
                let mut params = Vec::new();
                let mut va = false;
                let unspecified = self.s() == ")";
                if self.s() == "void" && self.next() == ")" {
                    self.i += 1;
                } else if !unspecified {
                    let old = !self.is_type() && self.s() != "...";
                    if old {
                        self.feature(Feature::OldParameters)?;
                    }
                    loop {
                        if self.eat("...") {
                            va = true;
                            break;
                        }
                        let (name, ty) = if old {
                            (self.id()?, INT)
                        } else {
                            let (b, _, _) = self.spec()?;
                            self.declarator(b)?
                        };
                        let ty = match self.types[ty] {
                            Type::Array(elem, _) => self.types.ptr(elem),
                            Type::Function { .. } => self.types.ptr(ty),
                            _ => ty,
                        };
                        params.push(Param { name, ty });
                        if !self.eat(",") {
                            break;
                        }
                    }
                }
                self.need(")")?;
                chain.push(Derived::Function(
                    params,
                    va,
                    unspecified && self.dialect.standard < Standard::C23,
                ));
            } else {
                break;
            }
        }
        for _ in 0..ptrs {
            chain.push(Derived::Pointer);
        }
        if chain.len() > 64 {
            return Err(self.err("declarator too deep"));
        }
        self.depth -= 1;
        Ok((name, chain))
    }
    fn declarator(&mut self, mut ty: T) -> Result<(String, T)> {
        let mut readonly = core::mem::take(&mut self.readonly);
        let (name, chain) = self.derived()?;
        for item in chain.into_iter().rev() {
            ty = match item {
                Derived::Pointer => self.types.pointer(ty, core::mem::take(&mut readonly)),
                Derived::Dynamic(code) => {
                    let slot = self.slot(16)?;
                    self.f.ops.extend(code);
                    self.f.ops.extend([
                        Kst(self.types.size(ty) as i64),
                        Bin(B::Mul, K::UL),
                        StackAlloc(slot),
                    ]);
                    self.types.add(Type::Vla(ty, slot))
                }
                Derived::Array(n) => self.types.add(Type::Array(ty, n)),
                Derived::Function(params, varargs, unspecified) => self.types.add(Type::Function {
                    ret: ty,
                    params,
                    varargs,
                    unspecified,
                }),
            };
        }
        Ok((name, ty))
    }
    pub(super) fn type_name(&mut self) -> Result<T> {
        let (base, _, _) = self.spec()?;
        let (_, ty) = self.declarator(base)?;
        Ok(ty)
    }
    pub(super) fn prototype(&mut self, name: &str, ty: T, internal: bool) -> Result<usize> {
        let old = self
            .statics
            .names
            .get(name)
            .or_else(|| {
                if internal {
                    None
                } else {
                    self.globals.names.get(name)
                }
            })
            .copied();
        if let Some(s) = old {
            if let Loc::Function(id) = s.loc {
                if !self.types.compatible(s.ty, ty) {
                    // Some legacy sources redeclare an integer-returning library
                    // routine with the wrong width. Accept only matching arguments
                    // and convert the result at the call site.
                    let legacy = self.dialect.extensions != Extensions::Reject
                        && id < self.library_end
                        && self.s() == ";"
                        && matches!((&self.types[s.ty],&self.types[ty]),
                        (Type::Function{ret:a,params:p,varargs:v,..},Type::Function{ret:b,params:q,varargs:w,..})
                        if (BOOL..=ULLONG).contains(a)&&(BOOL..=ULLONG).contains(b)&&v==w&&p.len()==q.len()
                        && p.iter().zip(q).all(|(x,y)|self.types.compatible(x.ty,y.ty)));
                    if !legacy {
                        return Err(self.err(&format!("conflicting declaration of {name}")));
                    }
                    self.warn(&format!(
                        "declaration of {name} changes its library return type"
                    ));
                }
                if !internal {
                    self.statics
                        .names
                        .insert(name.into(), Symbol { ty, loc: s.loc });
                }
                return Ok(id);
            }
            return Err(self.err(&format!("conflicting declaration of {name}")));
        }
        let id = self.module.funcs.len();
        self.module.funcs.push(Function {
            name: name.into(),
            ..Function::default()
        });
        let scope = if internal {
            &mut self.statics
        } else {
            &mut self.globals
        };
        scope.names.insert(
            name.into(),
            Symbol {
                ty,
                loc: Loc::Function(id),
            },
        );
        Ok(id)
    }
    fn function(&mut self, id: usize, ty: T) -> Result<()> {
        if !self.module.funcs[id].ops.is_empty() {
            return Err(self.err("duplicate function definition"));
        }
        let Type::Function {
            ret, mut params, ..
        } = self.types[ty].to_owned()
        else {
            return Err(self.err("expected function"));
        };
        while self.is_type() {
            let (base, _, _) = self.spec()?;
            loop {
                let (name, ty) = self.declarator(base)?;
                let p = params
                    .iter_mut()
                    .find(|p| p.name == name)
                    .ok_or_else(|| self.err("unknown K&R parameter"))?;
                p.ty = ty;
                if !self.eat(",") {
                    break;
                }
            }
            self.need(";")?;
        }
        self.need("{")?;
        self.f = core::mem::take(&mut self.module.funcs[id]);
        self.func_name = None;
        self.ret = ret;
        self.f.params = params.len();
        self.labels.clear();
        self.scopes.push(Scope::default());
        for arg in &params {
            if arg.name.is_empty() {
                return Err(self.err("parameter needs a name"));
            }
            let loc = Loc::Local(self.slot(8)?);
            self.bind(arg.name.to_owned(), Symbol { ty: arg.ty, loc })?;
        }
        for (i, p) in params.iter().enumerate() {
            if self.types.record(p.ty) {
                let n = self.types.size(p.ty);
                let temp = self.slot(n)?;
                self.emit(Addr(temp));
                self.emit(Local((i + 1) * 8, K::UL));
                self.emit(Copy(n));
                self.emit(Pop);
                if let Some(sym) = self.scope().names.get_mut(&p.name) {
                    sym.loc = Loc::Local(temp);
                }
            } else if p.ty == FLOAT {
                let n = (i + 1) * 8;
                self.f
                    .ops
                    .extend([Addr(n), Local(n, K::D), Store(K::F), Pop]);
            }
        }
        self.block()?;
        if let Some((name, _)) = self.labels.iter().find(|(_, (_, set))| !*set) {
            return Err(self.err(&format!("undefined label {name}")));
        }
        self.f.ops.extend([Kst(0), Ret]);
        self.module.funcs[id] = core::mem::take(&mut self.f);
        self.scopes.pop();
        Ok(())
    }
    pub(super) fn declare(&mut self, file: bool) -> Result<()> {
        if self.s() == "_Static_assert"
            || self.dialect.standard >= Standard::C23 && self.s() == "static_assert"
        {
            self.feature(Feature::StaticAssert)?;
            self.i += 1;
            self.need("(")?;
            let v = self.constant()?;
            let message = if self.eat(",") {
                if !self.s().starts_with('"') {
                    return Err(self.err("expected assertion message"));
                }
                let text = self.s().to_string();
                self.literal()?;
                text
            } else {
                if self.dialect.standard < Standard::C23 {
                    return Err(self.err("assertion message required before C23"));
                }
                String::new()
            };
            self.need(")")?;
            self.need(";")?;
            if v == 0 {
                return Err(self.err(&format!("static assertion failed {message}")));
            }
            return Ok(());
        }
        let (base, storage, requested) = self.spec()?;
        if self.eat(";") {
            return Ok(());
        }
        loop {
            let (name, mut ty) = self.declarator(base)?;
            if requested != 0
                && (requested < self.types.align(ty)
                    || storage == Storage::Alias
                    || self.types.function(ty))
            {
                return Err(self.err("invalid alignment for declaration"));
            }
            if name.is_empty() {
                return Err(self.err("missing declarator name"));
            }
            if storage == Storage::Alias {
                self.bind(
                    name,
                    Symbol {
                        ty,
                        loc: Loc::Alias,
                    },
                )?;
            } else if self.types.function(ty) {
                let id = self.prototype(&name, ty, storage == Storage::Internal)?;
                if file && (self.s() == "{" || self.is_type()) {
                    return self.function(id, ty);
                }
            } else {
                let initialized = self.eat("=");
                if let Type::Array(elem, 0) = self.types[ty] {
                    let count = if initialized && self.s().starts_with('"') {
                        let start = self.i;
                        let n = self.literal()?.len();
                        self.i = start;
                        n
                    } else if initialized && self.s() == "{" {
                        let mut count = 0usize;
                        let mut next = 0usize;
                        let mut first = true;
                        let mut level = 0;
                        for (pos, w) in self.ts.iter().enumerate().skip(self.i + 1) {
                            if level == 0 && w.s == "}" {
                                break;
                            }
                            if level == 0 && w.s == "," {
                                first = true;
                                continue;
                            }
                            if first {
                                if w.s == "[" {
                                    let Some(index) = self
                                        .ts
                                        .get(pos + 1)
                                        .and_then(|n| pp::number(&n.s))
                                        .filter(|v| *v < 16_777_216)
                                    else {
                                        return Err(self
                                            .err("inferred array requires a literal designator"));
                                    };
                                    next = index as usize;
                                }
                                next += 1;
                                count = count.max(next);
                                first = false;
                            }
                            if matches!(w.s.as_str(), "{" | "(") {
                                level += 1;
                            } else if matches!(w.s.as_str(), "}" | ")") {
                                level -= 1;
                            }
                        }
                        if self
                            .ts
                            .get(self.i + 1)
                            .is_some_and(|w| w.s != "{" && w.s != "[" && !w.s.starts_with('"'))
                        {
                            count = count.div_ceil(self.types.leaves(elem).max(1));
                        }
                        count
                    } else if storage == Storage::External {
                        0
                    } else {
                        return Err(self.err("incomplete array"));
                    };
                    ty = self.types.add(Type::Array(elem, count));
                }
                let n = self.types.size(ty);
                let persistent = file || matches!(storage, Storage::External | Storage::Internal);
                let loc = if let Type::Vla(_, slot) = self.types[ty] {
                    if persistent || initialized {
                        return Err(self.err("invalid variable length array"));
                    }
                    Loc::Dynamic(slot)
                } else if !persistent {
                    Loc::Local(self.slot(n)?)
                } else if storage == Storage::Internal {
                    Loc::Global(self.data(n)?)
                } else {
                    let sym = if let Some(sym) = self.globals.names.get(&name).copied() {
                        if !self.types.compatible(sym.ty, ty) {
                            return Err(
                                self.err(&format!("conflicting global declaration for {name}"))
                            );
                        }
                        if n > 0
                            && self.types.size(sym.ty) == 0
                            && let Loc::Global(old) = sym.loc
                        {
                            let new = self.data(n)?;
                            for f in self
                                .module
                                .funcs
                                .iter_mut()
                                .chain([&mut self.init, &mut self.f])
                            {
                                for op in &mut f.ops {
                                    if matches!(*op,Global(pos) if pos==old) {
                                        *op = Global(new);
                                    }
                                }
                            }
                            let sym = Symbol {
                                ty,
                                loc: Loc::Global(new),
                            };
                            self.globals.names.insert(name.to_owned(), sym);
                            sym
                        } else {
                            sym
                        }
                    } else {
                        let sym = Symbol {
                            ty,
                            loc: Loc::Global(self.data(n.max(1))?),
                        };
                        self.globals.names.insert(name.to_owned(), sym);
                        sym
                    };
                    if storage != Storage::External || initialized {
                        if initialized && self.defined.get(&name) == Some(&true) {
                            return Err(self.err("duplicate object definition"));
                        }
                        self.defined
                            .entry(name.to_owned())
                            .and_modify(|val| *val |= initialized)
                            .or_insert(initialized);
                    }
                    sym.loc
                };
                if !file || storage == Storage::Internal {
                    self.bind(name, Symbol { ty, loc })?;
                }
                if initialized {
                    if persistent {
                        core::mem::swap(&mut self.f, &mut self.init);
                    }
                    let addr = match loc {
                        Loc::Local(n) => Addr(n),
                        Loc::Global(n) => Global(n),
                        _ => return Err(self.err("invalid object")),
                    };
                    if self.s() == "{" {
                        self.f.ops.extend([addr, Clear(n)]);
                    }
                    self.initialize(ty, addr, 0, None, false)?;
                    if persistent {
                        core::mem::swap(&mut self.f, &mut self.init);
                    }
                }
            }
            if !self.eat(",") {
                break;
            }
        }
        self.need(";")
    }
}
