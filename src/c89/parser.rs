use super::{
    ir::{
        B, Function, K, Module,
        Op::{self, *},
        Sys,
    },
    pp::{self, Word},
    types::*,
};
use crate::{Diagnostic, Dialect, Extensions, Feature, Result, Standard, error};
use alloc::{
    borrow::ToOwned,
    collections::BTreeMap,
    format,
    string::{String, ToString},
    vec::Vec,
};

mod decl;
mod expr;
mod init;
mod stmt;

#[derive(Clone, Copy, Debug)]
enum Loc {
    Alias,
    Constant(i64),
    Local(usize),
    Dynamic(usize),
    Global(usize),
    Function(usize),
}
#[derive(Clone, Copy, Debug)]
struct Symbol {
    ty: T,
    loc: Loc,
}
#[derive(Clone, Copy, Debug)]
struct Expr {
    ty: T,
    place: bool,
    bits: Option<Bits>,
}
fn val(ty: T) -> Expr {
    Expr {
        ty,
        place: false,
        bits: None,
    }
}
fn place(ty: T) -> Expr {
    Expr {
        ty,
        place: true,
        bits: None,
    }
}
#[derive(Default)]
struct Scope {
    names: BTreeMap<String, Symbol>,
    tags: BTreeMap<String, T>,
}
#[derive(Default)]
struct Switch {
    values: Vec<(i64, usize)>,
    default: Option<usize>,
}
#[derive(Default)]
pub struct Compiler {
    func_name: Option<usize>,
    library_end: usize,
    readonly: bool,
    last_expr: T,
    dialect: Dialect,
    ts: Vec<Word>,
    i: usize,
    depth: usize,
    types: Types,
    globals: Scope,
    scopes: Vec<Scope>,
    statics: Scope,
    module: Module,
    f: Function,
    ret: T,
    init: Function,
    labels: BTreeMap<String, (usize, bool)>,
    controls: Vec<(usize, Option<usize>)>,
    switches: Vec<Switch>,
    defined: BTreeMap<String, bool>,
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
    fn feature(&mut self, f: Feature) -> Result<()> {
        self.dialect.check(f, self.at(), &mut self.module.warnings)
    }
    fn warn(&mut self, msg: &str) {
        let at = self.at();
        if self
            .module
            .warnings
            .last()
            .is_none_or(|e| e.offset != at || e.message != msg)
        {
            self.module.warnings.push(error(at, msg));
        }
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
        if !pp::ident(self.s())
            || self.dialect.standard.keyword(self.s())
            || matches!(
                self.s(),
                "int"
                    | "char"
                    | "short"
                    | "long"
                    | "float"
                    | "double"
                    | "void"
                    | "return"
                    | "if"
                    | "else"
                    | "switch"
                    | "case"
                    | "default"
                    | "break"
                    | "continue"
                    | "for"
                    | "while"
                    | "do"
                    | "struct"
                    | "enum"
                    | "union"
                    | "typedef"
                    | "register"
                    | "auto"
                    | "static"
                    | "extern"
                    | "const"
                    | "volatile"
                    | "signed"
                    | "unsigned"
                    | "goto"
                    | "sizeof"
            )
        {
            return Err(self.err("expected identifier"));
        }
        let name = self.s().to_string();
        self.i += 1;
        Ok(name)
    }
    fn enter(&mut self) -> Result<()> {
        self.depth += 1;
        if self.depth > 80 {
            return Err(self.err("nesting limit exceeded"));
        }
        Ok(())
    }
    fn lookup(&self, name: &str) -> Option<Symbol> {
        self.scopes
            .iter()
            .rev()
            .find_map(|s| s.names.get(name))
            .or_else(|| self.statics.names.get(name))
            .or_else(|| self.globals.names.get(name))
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
        if size == 0 || size > 16 * 1024 * 1024 || self.f.frame > 16 * 1024 * 1024 {
            return Err(self.err("invalid object size"));
        }
        Ok(self.f.slot(size))
    }
    fn data(&mut self, n: usize) -> Result<usize> {
        if n == 0 || n > 32 * 1024 * 1024 || self.module.data.len() > 64 * 1024 * 1024 {
            return Err(self.err("invalid static object size"));
        }
        let base = self.module.data.len().next_multiple_of(8);
        self.module.data.resize(base + n, 0);
        Ok(base)
    }
    pub fn prelude(&mut self, ts: Vec<Word>) -> Result<()> {
        self.unit(ts)?;
        self.library_end = self.module.funcs.len();
        self.globals.names.append(&mut self.statics.names);
        self.globals.tags.append(&mut self.statics.tags);
        Ok(())
    }
    pub fn unit(&mut self, ts: Vec<Word>) -> Result<()> {
        self.dialect = ts.first().map_or_else(Dialect::default, |w| w.dialect);
        self.ts = ts;
        self.i = 0;
        self.statics = Scope::default();
        self.depth = 0;
        while self.i < self.ts.len() {
            self.declare(true)?;
        }
        self.ts.clear();
        Ok(())
    }
    #[cfg(not(target_os = "none"))]
    pub fn imports_only(&mut self) {
        self.init = Function::default();
        self.defined.clear();
    }
    #[cfg(not(target_os = "none"))]
    pub fn linkage(&self) -> super::native::object::Linkage {
        let mut links = super::native::object::Linkage::default();
        for (name, sym) in &self.globals.names {
            match sym.loc {
                Loc::Function(id) => {
                    links.functions.insert(id);
                }
                Loc::Global(pos) => {
                    links.objects.insert(
                        pos,
                        (
                            name.clone(),
                            self.defined.contains_key(name),
                            self.types.size(sym.ty),
                        ),
                    );
                }
                _ => {}
            }
        }
        links
    }
    pub fn finish(mut self, check: bool) -> Result<Module> {
        self.init.ops.extend([Kst(0), Ret]);
        self.module.funcs[0] = self.init;
        if let Some(Symbol {
            loc: Loc::Function(id),
            ..
        }) = self.globals.names.get("main")
        {
            self.module.main = *id;
        }
        if check {
            return Ok(self.module);
        }
        if self.module.main == 0 {
            return Err(error(0, "missing main function"));
        }
        for f in &self.module.funcs {
            for op in &f.ops {
                if let Func(id) | Direct(id, _) = *op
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
            if !refs.is_empty() && !self.defined.contains_key(n) {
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
        Ok(self.module)
    }
}
