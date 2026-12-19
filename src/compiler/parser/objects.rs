//! File-scope and block extern declarations share the same allocation.
//! Composite types and alignment can change as more declarations arrive.
use super::*;
use alloc::collections::BTreeSet;

#[derive(Clone, Copy, Default)]
struct Allocation {
    bytes: usize,
    requested: usize,
    definition: Option<bool>, // None = declaration, false = tentative, true = initialized
}
#[derive(Default)]
pub(super) struct Objects {
    external: BTreeMap<String, Allocation>,
    internal: BTreeMap<String, Allocation>,
    incomplete: BTreeSet<String>,
}
impl Objects {
    pub(super) fn defined(&self, name: &str) -> bool {
        self.external
            .get(name)
            .is_some_and(|x| x.definition.is_some())
    }
    #[cfg(not(target_os = "none"))]
    pub(super) fn imports_only(&mut self) {
        for a in self.external.values_mut() {
            a.definition = None;
            a.requested = 0;
        }
    }
}

pub(super) struct Declaration {
    pub ty: T,
    pub qualifiers: Qualifiers,
    pub thread: bool,
    pub requested: usize,
    pub internal: bool,
    pub external: bool,
    pub initialized: bool,
}
impl Loc {
    pub(super) fn address(self) -> Option<usize> {
        match self {
            Self::Global(addr) | Self::Thread(addr) | Self::Frozen(Global(addr), _) => Some(addr),
            _ => None,
        }
    }
}

impl Compiler {
    pub(super) fn static_slot(&mut self, n: usize, align: usize, thread: bool) -> Result<Loc> {
        if thread {
            let header = super::decl::tls_header(align);
            let storage = n.max(1).saturating_mul(2).saturating_add(header);
            Ok(Loc::Thread(self.data(storage, align)? + header))
        } else {
            Ok(Loc::Global(self.data(n.max(1), align)?))
        }
    }

    fn relocate_static(&mut self, old: usize, loc: Loc) {
        let new = loc.address().unwrap();
        self.tls.remove(&old);
        for sym in self
            .statics
            .names
            .values_mut()
            .chain(self.scopes.iter_mut().flat_map(|s| s.names.values_mut()))
        {
            if sym.loc.address() == Some(old) {
                sym.loc = match sym.loc {
                    Loc::Frozen(_, id) => Loc::Frozen(Global(new), id),
                    _ => loc,
                };
            }
        }
        for f in self
            .module
            .funcs
            .iter_mut()
            .chain(self.inline.pending())
            .chain([&mut self.init, &mut self.f])
        {
            for op in &mut f.ops {
                if matches!(*op,Global(p) if p==old) {
                    *op = Global(new);
                }
            }
        }
    }
    pub(super) fn linked_object(&mut self, name: &str, d: Declaration) -> Result<Symbol> {
        let visible = self.statics.names.get(name).copied();
        // extern inherits an earlier visible declaration's internal linkage.
        let internal = d.internal
            || d.external
                && self.objects.internal.contains_key(name)
                && self.lookup(name).is_some_and(|s| {
                    s.loc.address().is_some()
                        && s.loc.address() == visible.and_then(|v| v.loc.address())
                });
        if visible.is_some()
            && internal != self.objects.internal.contains_key(name)
            && self.scopes.is_empty()
        {
            return Err(self.err("conflicting object linkage"));
        }
        let (previous, info) = if internal {
            (visible, self.objects.internal.get(name))
        } else {
            (
                self.globals.names.get(name).copied(),
                self.objects.external.get(name),
            )
        };
        let mut info = info.copied().unwrap_or_default();
        let mut ty = d.ty;
        if let Some(prev) = previous {
            if prev.loc.address().is_none()
                || prev.qualifiers != d.qualifiers
                || !self.types.compatible(prev.ty, ty)
            {
                return Err(self.err(&format!("conflicting global declaration for {name}")));
            }
            if matches!(prev.loc, Loc::Thread(_)) != d.thread {
                return Err(self.err("conflicting thread_local declarations"));
            }
            ty = self.types.composite(ty, prev.ty);
        }
        if d.requested != 0 {
            if info.requested != 0 && info.requested != d.requested {
                return Err(self.err("conflicting alignment declarations"));
            }
            info.requested = d.requested;
        }
        let n = self.types.size(ty);
        if d.initialized || !d.external {
            if n == 0 && (internal || d.initialized || d.thread || ty == VOID) {
                return Err(self.err("incomplete object definition"));
            }
            if d.initialized || d.thread {
                if info.definition == Some(true) {
                    return Err(self.err("duplicate object definition"));
                }
                info.definition = Some(true);
            } else {
                info.definition.get_or_insert(false);
            }
        }
        if !internal && n == 0 && info.definition.is_some() {
            self.objects.incomplete.insert(name.into());
        }
        let align = info.requested.max(self.types.align(ty));
        self.module.zero_align = self.module.zero_align.max(align);
        let loc = if let Some(sym) = previous {
            let old = sym.loc.address().unwrap();
            if n > info.bytes || self.layout.alignment(old) < align {
                let loc = self.static_slot(n, align, d.thread)?;
                self.relocate_static(old, loc);
                loc
            } else {
                sym.loc
            }
        } else {
            self.static_slot(n, align, d.thread)?
        };
        info.bytes = info.bytes.max(n);
        if let Loc::Thread(pos) = loc
            && info.definition.is_some()
        {
            self.tls.insert(pos, (n, align));
        }
        let sym = Symbol {
            qualifiers: d.qualifiers,
            register: false,
            ty,
            loc,
        };
        if internal {
            self.objects.internal.insert(name.into(), info);
        } else {
            self.globals.names.insert(name.into(), sym);
            self.objects.external.insert(name.into(), info);
        }
        // The linker needs the full allocation, but a declaration
        // in another translation unit is not visible here.
        let local = if let Some(prior) = self
            .lookup(name)
            .filter(|s| s.loc.address() == sym.loc.address())
        {
            if previous.is_some_and(|p| p.ty == prior.ty) {
                ty
            } else {
                self.types.composite(d.ty, prior.ty)
            }
        } else {
            d.ty
        };
        Ok(Symbol { ty: local, ..sym })
    }

    pub(super) fn complete_objects(&mut self) -> Result<()> {
        // An external tentative array still lacking a bound has one element.
        // A forward-declared record may also have been completed since use.
        for name in core::mem::take(&mut self.objects.incomplete) {
            let sym = self.globals.names[&name];
            let ty = if let Type::Array(elem, 0) = self.types[sym.ty] {
                self.types.add(Type::Array(elem, 1))
            } else {
                sym.ty
            };
            if self.types.size(ty) == 0 {
                return Err(self.err("incomplete tentative object"));
            }
            self.linked_object(
                &name,
                Declaration {
                    ty,
                    qualifiers: sym.qualifiers,
                    thread: false,
                    requested: 0,
                    internal: false,
                    external: true,
                    initialized: false,
                },
            )?;
        }
        self.objects.internal.clear();
        Ok(())
    }
}
