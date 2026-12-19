use super::{
    ir::{
        A, B, Bytes, Function, K, Layout, Module,
        Op::{self, *},
        Property, Sys,
    },
    pp::{self, Word},
    types::*,
};
use crate::{Diagnostic, Result, error};
use alloc::{
    borrow::ToOwned,
    collections::BTreeMap,
    format,
    string::{String, ToString},
    vec::Vec,
};

// Native frame slots and the small code model use signed 32-bit
// displacements. Validate the complete layout, including alignment padding.
const MAX_OFFSET: usize = i32::MAX as usize;
pub(super) const MAX_ALIGN: usize = 4096;
mod atomic;
mod attributes;
use attributes::*;
mod complex;
mod constant;
mod decl;
mod enumeration;
mod expr;
mod fenv;
pub(super) use fenv::standard_rounding_call;
mod init;
mod inline;
mod integer;
mod objects;
use integer::Integer;
mod stmt;
#[cfg(any(target_os = "none", test))]
mod storage;
mod wide;

#[derive(Clone, Copy, Debug)]
enum Loc {
    Alias,
    Inferring,
    Constant(i64),
    Frozen(Op, usize),
    Local(usize),
    Dynamic(usize, usize),
    Global(usize),
    Thread(usize),
    Function(usize),
}
#[derive(Clone, Copy, Debug)]
struct Symbol {
    register: bool,
    qualifiers: Qualifiers,
    ty: T,
    loc: Loc,
}
#[derive(Clone, Copy, Debug)]
struct Frozen {
    object: usize,
    offset: usize,
    start: usize,
}
// Preserve the source-level distinction between an integer zero, an
// integer zero cast to void *, and a pointer whose value happens to be null.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Form {
    Ordinary,
    FloatLiteral,
    VoidNull,
    NonIce,
    // A member of a record value is address-backed in the IR only.
    TemporaryMember,
}

#[derive(Clone, Copy, Debug)]
struct Expr {
    start: usize,
    form: Form,
    register: bool,
    must_use: u32,
    call_at: u32,
    qualifiers: Qualifiers,
    ty: T,
    place: bool,
    bits: Option<Bits>,
    frozen: Option<Frozen>,
}
impl Expr {
    fn lvalue(self) -> bool {
        self.place && self.form != Form::TemporaryMember
    }

    // A narrow unsigned int bit-field has only values representable
    // in int. Preserve its declared type outside promotion contexts.
    fn arithmetic_type(self, loaded: T) -> T {
        if underlying(loaded) == UINT && self.bits.is_some_and(|b| b.width < 32) {
            INT
        } else {
            loaded
        }
    }
    fn ice_operand(self) -> bool {
        self.form != Form::NonIce && integral(self.ty)
    }
}
fn val(ty: T) -> Expr {
    Expr {
        start: 0,
        form: Form::Ordinary,
        register: false,
        must_use: 0,
        call_at: 0,
        ty,
        place: false,
        bits: None,
        frozen: None,
        qualifiers: Qualifiers::NONE,
    }
}
fn place(ty: T) -> Expr {
    Expr {
        start: 0,
        form: Form::Ordinary,
        register: false,
        must_use: 0,
        call_at: 0,
        ty,
        place: true,
        bits: None,
        frozen: None,
        qualifiers: Qualifiers::NONE,
    }
}
#[derive(Default)]
struct Scope {
    outer_fp: fenv::State,
    deprecated: BTreeMap<String, u32>,
    names: BTreeMap<String, Symbol>,
    tags: BTreeMap<String, T>,
}
#[derive(Default)]
struct Switch {
    fallthrough: bool,
    ty: T,
    values: BTreeMap<i64, usize>,
    wide_values: BTreeMap<Integer, usize>,
    default: Option<usize>,
}
struct VariableScope {
    depth: usize,
    start: usize,
    end: usize,
    allocation: Option<usize>,
}
#[derive(Default)]
pub struct Compiler {
    #[cfg(target_os = "none")]
    storage: storage::Storage,
    marks: Marks,
    fp: fenv::Environment,
    inline: inline::Inline,
    builtin_count: usize,
    variable_scopes: Vec<VariableScope>,
    func_name: Option<usize>,
    constants: Vec<init::Constants>,
    constant_init: Option<usize>,
    wide_literals: BTreeMap<usize, Integer>,
    literal_initializers: BTreeMap<usize, usize>,

    qualifiers: Qualifiers,
    in_parameter: bool,
    prototype_star: bool,
    bounds: BTreeMap<T, (Function, bool)>,

    ts: Vec<Word>,
    i: usize,
    stack_origin: usize,
    stack_budget: usize,
    types: Types,
    globals: Scope,
    builtins: Scope,
    runtime: bool,
    scopes: Vec<Scope>,
    statics: Scope,
    module: Module,
    layout: Layout,
    f: Function,
    ret: T,
    init: Function,
    tls: BTreeMap<usize, (usize, usize)>,
    objects: objects::Objects,
    labels: BTreeMap<String, (usize, bool)>,
    controls: Vec<(usize, Option<usize>)>,
    switches: Vec<Switch>,
    external: BTreeMap<String, Vec<usize>>,
}
impl Compiler {
    fn s(&self) -> &str {
        self.ts.get(self.i).map_or("", |w| &w.s)
    }
    fn next(&self) -> &str {
        self.ts.get(self.i + 1).map_or("", |w| &w.s)
    }
    fn at(&self) -> usize {
        self.ts
            .get(self.i)
            .or_else(|| self.ts.last())
            .map_or(0, |w| w.at)
    }
    fn err(&self, msg: &str) -> Diagnostic {
        error(self.at(), format!("{msg} near '{}'", self.s()))
    }
    fn eat(&mut self, s: &str) -> bool {
        if self.s() == s {
            self.i += 1;
            true
        } else {
            false
        }
    }
    fn need(&mut self, s: &str) -> Result<()> {
        if self.eat(s) {
            Ok(())
        } else {
            Err(self.err(&format!("expected '{s}'")))
        }
    }
    fn id(&mut self) -> Result<String> {
        let name = self.s();
        if !pp::ident(name) || crate::standard::keyword(name).is_some() {
            return Err(self.err("expected identifier"));
        }
        let name = name.to_string();
        self.i += 1;
        Ok(name)
    }
    // Use the actual stack distance from the start of this parser segment.
    // A long expression and a large declaration use very different frames.
    #[inline]
    fn nested<T: Send>(&mut self, parse: impl FnOnce(&mut Self) -> Result<T> + Send) -> Result<T> {
        let marker = 0u8;
        if core::ptr::from_ref(&marker)
            .addr()
            .abs_diff(self.stack_origin)
            < self.stack_budget
        {
            parse(self)
        } else {
            self.grow_stack(parse)
        }
    }
    #[cfg(not(target_os = "none"))]
    #[cold]
    fn grow_stack<T: Send>(
        &mut self,
        parse: impl FnOnce(&mut Self) -> Result<T> + Send,
    ) -> Result<T> {
        const SEGMENT: usize = 8 * 1024 * 1024;
        let saved = (self.stack_origin, self.stack_budget);
        let result = std::thread::scope(|s| {
            std::thread::Builder::new()
                .stack_size(SEGMENT)
                .spawn_scoped(s, || {
                    let marker = 0u8;
                    self.stack_origin = core::ptr::from_ref(&marker).addr();
                    self.stack_budget = SEGMENT - 512 * 1024;
                    parse(self)
                })
                .map(|thread| {
                    thread
                        .join()
                        .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
                })
        });
        (self.stack_origin, self.stack_budget) = saved;
        result.map_err(|_| self.err("cannot allocate parser stack"))?
    }
    #[cfg(target_os = "none")]
    #[cold]
    fn grow_stack<T: Send>(&mut self, _: impl FnOnce(&mut Self) -> Result<T> + Send) -> Result<T> {
        Err(self.err("not enough stack space in the guest process"))
    }
    fn lookup(&self, name: &str) -> Option<Symbol> {
        self.scopes
            .iter()
            .rev()
            .find_map(|s| s.names.get(name))
            .or_else(|| self.statics.names.get(name))
            .or_else(|| {
                if self.runtime || name.starts_with("__") {
                    self.builtins
                        .names
                        .get(name)
                        .or_else(|| self.globals.names.get(name))
                } else {
                    None
                }
            })
            .copied()
    }
    fn scope(&mut self) -> &mut Scope {
        self.scopes.last_mut().unwrap_or(&mut self.statics)
    }
    fn bind(&mut self, name: String, sym: Symbol) -> Result<()> {
        if self.scope().names.insert(name, sym).is_some() {
            return Err(self.err("duplicate declaration"));
        }
        Ok(())
    }
    fn emit(&mut self, op: Op) {
        self.f.ops.push(op);
    }
    fn label(&mut self) -> usize {
        self.f.label()
    }
    fn slot(&mut self, size: usize) -> Result<usize> {
        self.aligned_slot(size, 8)
    }
    fn aligned_slot(&mut self, size: usize, align: usize) -> Result<usize> {
        let padded = size.saturating_add(align.saturating_sub(8));
        if size == 0 || self.f.frame.saturating_add(padded) > MAX_OFFSET - 32 {
            return Err(self.err("invalid object size"));
        }
        let slot = self.f.slot(padded);
        if align > 8 {
            self.f.aligned.push((slot, align));
        }
        Ok(slot)
    }
    fn data(&mut self, n: usize, align: usize) -> Result<usize> {
        let align = align.max(if n >= 256 {
            64
        } else if n >= 16 {
            16
        } else {
            8
        });
        let base = self.module.zero_size.next_multiple_of(align);
        if n == 0 || base.saturating_add(n) > MAX_OFFSET {
            return Err(self.err("invalid static object size"));
        }
        self.module.zero_align = self.module.zero_align.max(align);
        self.module.zero_size = base + n;
        self.layout.allocate(base, n, align);
        Ok(base)
    }
    pub fn prelude(&mut self, ts: Vec<Word>) -> Result<()> {
        self.runtime_unit(ts)?;
        self.builtins = core::mem::take(&mut self.statics);
        self.builtin_count = self.module.funcs.len();
        Ok(())
    }
    pub fn runtime_unit(&mut self, ts: Vec<Word>) -> Result<()> {
        self.runtime = true;
        self.unit(ts)?;
        self.runtime = false;
        Ok(())
    }
    // Library declarations and bodies come from a single source. The
    // prelude already owns the parameter names and types of each function.
    pub fn runtime_definition(&mut self, definition: super::library::Definition) -> Result<()> {
        let Some(&Symbol {
            ty,
            loc: Loc::Function(id),
            ..
        }) = self.builtins.names.get(definition.name)
        else {
            return Err(error(0, "missing runtime declaration"));
        };
        self.runtime = true;
        let marker = 0u8;
        self.begin_unit(definition.tokens()?, &marker);
        let first = self.types.entries.len();
        let globals = self.globals.names.len();
        self.function(id, ty)?;
        #[cfg(target_os = "none")]
        self.storage.save(id, &mut self.module.funcs[id].ops);
        // All interfaces live in the prelude. No other function can
        // reference types local to this body unless it declared an extern.
        if globals == self.globals.names.len() {
            self.types.discard_local_types(first);
            self.marks.types.retain(|&t, _| type_index(t) < first);
            self.bounds.retain(|&t, _| t < first);
        }
        if self.i != self.ts.len() {
            return Err(self.err("expected a single runtime function body"));
        }
        self.ts = Vec::new();
        self.runtime = false;
        Ok(())
    }
    fn begin_unit(&mut self, ts: Vec<Word>, marker: &u8) {
        self.ts = ts;
        self.i = 0;
        self.fp = fenv::Environment::default();
        self.statics = Scope::default();
        if !self.runtime {
            self.types.begin_unit();
            self.marks
                .functions
                .retain(|id, _| *id < self.builtin_count);
        }
        self.stack_origin = core::ptr::from_ref(marker).addr();
        // Leave headroom for diagnostics and the host's thread builder.
        self.stack_budget = if cfg!(target_os = "none") {
            144 * 1024
        } else {
            384 * 1024
        };
    }
    pub fn unit(&mut self, ts: Vec<Word>) -> Result<()> {
        let marker = 0u8;
        self.begin_unit(ts, &marker);
        while self.i < self.ts.len() {
            if self.fp_pragmas() {
                continue;
            }
            self.declare(true)?;
        }
        self.finish_inlines()?;
        // The next translation unit, including each on-demand library
        // definition, is tokenized before it is passed to unit().
        self.ts = Vec::new();
        self.complete_objects()
    }
    #[cfg(not(target_os = "none"))]
    pub fn imports_only(&mut self) {
        self.init = Function::default();
        self.layout.initializers.clear();
        self.objects.imports_only();
        self.tls.clear();
    }
    #[cfg(not(target_os = "none"))]
    pub fn linkage(&self) -> super::native::object::Linkage {
        let mut links = super::native::object::Linkage::default();
        for (name, sym) in &self.globals.names {
            match sym.loc {
                Loc::Function(id) => {
                    links.functions.insert(id);
                }
                Loc::Global(pos) | Loc::Thread(pos) => {
                    links.objects.insert(
                        pos,
                        (
                            name.clone(),
                            self.objects.defined(name),
                            if matches!(sym.loc, Loc::Thread(_)) {
                                self.types.size(sym.ty).saturating_mul(2)
                            } else {
                                self.types.size(sym.ty)
                            },
                        ),
                    );
                }
                _ => {}
            }
        }
        links
    }
    pub fn finish(self, check: bool) -> Result<Module> {
        Ok(self.finish_mapped(check)?.0)
    }
    pub fn finish_mapped(mut self, check: bool) -> Result<(Module, Layout)> {
        // Register TLS after all initializers, before main can create
        // workers. The main thread always uses the original object.
        if let Some(Symbol {
            loc: Loc::Function(id),
            ..
        }) = self.globals.names.get("__rcc_tls_register")
        {
            for (base, (size, align)) in core::mem::take(&mut self.tls) {
                self.init.ops.extend([
                    Global(base),
                    Kst(size as i64),
                    Kst(align as i64),
                    Op::direct(*id, 3),
                    Pop,
                ]);
            }
        }
        self.init.ops.extend([Kst(0), Ret]);
        self.module.funcs[0] = core::mem::take(&mut self.init);
        #[cfg(target_os = "none")]
        {
            self.types = Types::default();
            self.builtins = Scope::default();
            core::mem::take(&mut self.storage).restore(&mut self.module.funcs);
        }
        self.materialize_wide();
        self.module.layout(&mut self.layout);
        if let Some(Symbol {
            loc: Loc::Function(id),
            ..
        }) = self.globals.names.get("main")
        {
            self.module.main = *id;
        }
        if check {
            return Ok((self.module, self.layout));
        }
        if self.module.main == 0 {
            return Err(error(0, "missing main function"));
        }
        for f in &self.module.funcs {
            for op in &f.ops {
                if let Func(id) | Direct(id, _, _) = *op
                    && self.module.funcs[id].ops.is_empty()
                {
                    return Err(error(
                        0,
                        format!("undefined function '{}'", self.module.funcs[id].name),
                    ));
                }
            }
        }
        if self.module.funcs[self.module.main].ops.is_empty() {
            return Err(error(0, "undefined main"));
        }
        for (n, refs) in &self.external {
            if !refs.is_empty() && !self.objects.defined(n) {
                return Err(error(0, format!("undefined object '{n}'")));
            }
        }
        self.module.finish = self.globals.names.get("__rcc_finish").and_then(|s| {
            if let Loc::Function(id) = s.loc {
                Some(id)
            } else {
                None
            }
        });
        Ok((self.module, self.layout))
    }
}
