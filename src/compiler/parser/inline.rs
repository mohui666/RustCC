//! External inline definitions (6.7.5). A later file-scope declaration
//! without inline, or with extern, makes a tentative inline body the
//! external definition. Classify it only at the end of this unit.
use super::*;

#[derive(Default)]
struct Declarations {
    external: bool,
    defined: bool,
    inline: Option<usize>,
}
struct Body {
    id: usize,
    function: Function,
    at: usize,
    problem: Option<Diagnostic>,
}
#[derive(Default)]
pub(super) struct Inline {
    declarations: BTreeMap<usize, Declarations>,
    bodies: Vec<Body>,
    active: Option<usize>,
    problem: Option<Diagnostic>,
}
impl Inline {
    pub(super) fn pending(&mut self) -> impl Iterator<Item = &mut Function> {
        self.bodies.iter_mut().map(|body| &mut body.function)
    }
}
impl Compiler {
    pub(super) fn declare_function_linkage(
        &mut self,
        id: usize,
        name: &str,
        file: bool,
        inline: bool,
        explicit_extern: bool,
    ) -> Result<()> {
        if self.runtime
            || !matches!(self.globals.names.get(name),Some(Symbol{loc:Loc::Function(n),..}) if *n==id)
        {
            return Ok(());
        }
        let at = self.at();
        let definition = file && self.s() == "{";
        let decl = self.inline.declarations.entry(id).or_default();
        if inline {
            decl.inline = Some(at);
        }
        if file && (!inline || explicit_extern) {
            decl.external = true;
        }
        if definition {
            if decl.defined {
                return Err(error(at, "duplicate function definition"));
            }
            decl.defined = true;
            if !decl.external {
                self.inline.active = Some(at);
            }
        }
        Ok(())
    }
    pub(super) fn parsing_inline(&self) -> bool {
        self.inline.active.is_some()
    }
    pub(super) fn inline_static(&mut self, readonly: bool) {
        if self.parsing_inline() && !readonly && self.inline.problem.is_none() {
            self.inline.problem =
                Some(self.err("modifiable static or thread object in inline definition"));
        }
    }
    pub(super) fn inline_reference(&mut self, name: &str, loc: Loc, at: usize) {
        if !self.parsing_inline() || self.inline.problem.is_some() {
            return;
        }
        let internal = match loc {
            Loc::Function(id) => {
                !matches!(self.globals.names.get(name),Some(Symbol{loc:Loc::Function(n),..}) if *n==id)
            }
            _ if let Some(addr) = loc.address() => {
                self.statics.names.get(name).and_then(|s| s.loc.address()) == Some(addr)
                    && self.globals.names.get(name).and_then(|s| s.loc.address()) != Some(addr)
            }
            _ => false,
        };
        if internal {
            self.inline.problem = Some(error(
                at,
                format!("internal linkage reference to '{name}' in inline definition"),
            ));
        }
    }
    pub(super) fn publish_function(&mut self, id: usize) {
        // The parser appends operations geometrically. A sealed definition
        // can release its unused tail before parsing the next one.
        self.f.ops.shrink_to_fit();
        let function = core::mem::take(&mut self.f);
        if let Some(at) = self.inline.active.take() {
            self.inline.bodies.push(Body {
                id,
                function,
                at,
                problem: self.inline.problem.take(),
            });
        } else {
            self.module.funcs[id] = function;
        }
    }
    pub(super) fn finish_inlines(&mut self) -> Result<()> {
        let unit = core::mem::take(&mut self.inline);
        for (id, decl) in &unit.declarations {
            if let Some(at) = decl.inline
                && !decl.defined
            {
                return Err(error(
                    at,
                    format!(
                        "inline function '{}' needs a definition in this translation unit",
                        self.module.funcs[*id].name
                    ),
                ));
            }
        }
        for body in unit.bodies {
            if unit.declarations[&body.id].external {
                if !self.module.funcs[body.id].ops.is_empty() {
                    return Err(error(body.at, "duplicate function definition"));
                }
                self.module.funcs[body.id] = body.function;
            } else if let Some(problem) = body.problem {
                return Err(problem);
            }
            // For an inline-only body choose the external definition for all
            // calls. Direct calls and function pointers use the same symbol
            // in the interpreter, complete images and relocatable objects.
        }
        Ok(())
    }
}
