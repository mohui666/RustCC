//! Attribute syntax and diagnostics (6.7.13). Attributes on an identifier and
//! on its type have different targets, even in the same declarator.
use super::*;

#[derive(Clone, Copy, Default)]
pub(super) struct Attrs {
    bits: u8,
    pub(super) property: Property,
    pub(super) deprecated: u32,
    pub(super) nodiscard: u32,
}

pub(super) const UNUSED: u8 = 1;
pub(super) const DEPRECATED: u8 = 2;
pub(super) const NODISCARD: u8 = 4;
pub(super) const FALLTHROUGH: u8 = 8;
pub(super) const NORETURN: u8 = 16;
pub(super) const FUNCTION_TYPE: u8 = 32;
pub(super) const INLINE: u8 = 64;
pub(super) const SPEC_NORETURN: u8 = 128;
pub(super) const NAMED: u8 = UNUSED | DEPRECATED;
pub(super) const FUNCTION: u8 = NAMED | NODISCARD | NORETURN | SPEC_NORETURN | INLINE;

#[derive(Default)]
pub(super) struct Marks {
    // Zero indicates absence. A bare [[nodiscard]] has an empty message.
    pub(super) notes: Vec<String>,
    pub(super) functions: BTreeMap<usize, Attrs>,
    pub(super) types: BTreeMap<T, Attrs>,
    pub(super) deprecated_context: bool,
}

impl Attrs {
    pub(super) fn has(self, bit: u8) -> bool {
        self.bits & bit != 0
    }
    pub(super) fn mark(&mut self, bit: u8) {
        self.bits |= bit;
    }
    pub(super) fn merge(mut self, rhs: Self) -> Self {
        self.bits |= rhs.bits;
        self.property = self.property.max(rhs.property);
        if rhs.deprecated != 0 {
            self.deprecated = rhs.deprecated;
        }
        if rhs.nodiscard != 0 {
            self.nodiscard = rhs.nodiscard;
        }
        self
    }
    pub(super) fn check(self, allowed: u8, c: &Compiler) -> Result<()> {
        let bad = self.bits & !allowed;
        if bad == 0 {
            return Ok(());
        }
        let name = match bad.isolate_lowest_one() {
            UNUSED => "maybe_unused",
            DEPRECATED => "deprecated",
            NODISCARD => "nodiscard",
            FALLTHROUGH => "fallthrough",
            NORETURN => "noreturn",
            SPEC_NORETURN => "_Noreturn",
            INLINE => "inline",
            _ => "function type",
        };
        Err(c.err(&format!("invalid placement of {name}")))
    }
}

impl Compiler {
    // An unrecognized vendor clause is ignored only after all its
    // delimiters have been checked. No recursion for deeply nested clauses.
    fn balanced_attribute(&mut self) -> Result<()> {
        let mut stack = alloc::vec![")"];
        while !stack.is_empty() {
            match self.s() {
                "" => return Err(self.err("unterminated attribute")),
                "(" => stack.push(")"),
                "[" => stack.push("]"),
                "{" => stack.push("}"),
                ")" | "]" | "}" if stack.pop() != Some(self.s()) => {
                    return Err(self.err("unbalanced attribute token"));
                }
                _ => {}
            }
            self.i += 1;
        }
        Ok(())
    }
    // Diagnostics use the common encoding of all adjacent literals.
    pub(super) fn message_text(&mut self) -> Result<String> {
        let (ty, text) = self.string_data()?;
        let width = self.types.size(ty);
        let bytes = &text[..text.len() - width];
        Ok(match width {
            1 => String::from_utf8_lossy(bytes).into_owned(),
            2 => char::decode_utf16(
                bytes
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|u| u16::from_le_bytes(*u)),
            )
            .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
            .collect(),
            _ => bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|u| {
                    char::from_u32(u32::from_le_bytes(*u)).unwrap_or(char::REPLACEMENT_CHARACTER)
                })
                .collect(),
        })
    }
    fn attribute_message(&mut self, clause: bool) -> Result<u32> {
        let msg = if clause {
            if self.string_type().is_none() {
                return Err(self.err("expected attribute string"));
            }
            let text = self.message_text()?;
            self.need(")")?;
            text
        } else {
            String::new()
        };
        self.marks.notes.push(msg);
        Ok(self.marks.notes.len() as u32)
    }
    pub(super) fn attributes(&mut self) -> Result<Attrs> {
        let mut a = Attrs::default();
        while self.s() == "[" && self.next() == "[" {
            self.i += 2;
            while self.s() != "]" {
                if self.eat(",") {
                    continue;
                }
                if !pp::ident(self.s()) {
                    return Err(self.err("expected attribute name"));
                }
                let start = self.i;
                self.i += 1;
                if self.eat(":") {
                    self.need(":")?;
                    if !pp::ident(self.s()) {
                        return Err(self.err("expected qualified attribute name"));
                    }
                    self.i += 1;
                    if self.eat("(") {
                        self.balanced_attribute()?;
                    }
                } else {
                    let clause = self.eat("(");
                    let kind = match crate::standard::attribute(&self.ts[start].s) {
                        "nodiscard" => NODISCARD,
                        "deprecated" => DEPRECATED,
                        "maybe_unused" => UNUSED,
                        "fallthrough" => FALLTHROUGH,
                        "noreturn" => NORETURN,
                        "reproducible" => {
                            a.property = a.property.max(Property::Reproducible);
                            FUNCTION_TYPE
                        }
                        "unsequenced" => {
                            a.property = Property::Unsequenced;
                            FUNCTION_TYPE
                        }
                        _ => return Err(error(self.ts[start].at, "unknown standard attribute")),
                    };
                    match kind {
                        DEPRECATED => a.deprecated = self.attribute_message(clause)?,
                        NODISCARD => a.nodiscard = self.attribute_message(clause)?,
                        _ if clause => return Err(self.err("attribute takes no arguments")),
                        _ => {}
                    }
                    a.mark(kind);
                }
                if !self.eat(",") {
                    break;
                }
            }
            self.need("]")?;
            self.need("]")?;
        }
        Ok(a)
    }

    pub(super) fn mark_name(&mut self, name: &str, note: u32) {
        if note != 0 {
            self.scope().deprecated.insert(name.into(), note);
        }
    }
    fn note(&mut self, at: usize, note: u32, mut message: String) {
        let text = &self.marks.notes[note as usize - 1];
        if !text.is_empty() {
            message.push_str(": ");
            message.push_str(text);
        }
        self.module.warnings.push(error(at, message));
    }
    pub(super) fn deprecated(&mut self, at: usize, name: &str, note: u32) {
        if note != 0 && !self.marks.deprecated_context {
            self.note(at, note, format!("'{name}' is deprecated"));
        }
    }
    pub(super) fn use_name(&mut self, at: usize, name: &str) {
        if self.marks.notes.is_empty() || self.marks.deprecated_context {
            return;
        }
        let note = self
            .scopes
            .iter()
            .rev()
            .find(|s| s.names.contains_key(name))
            .unwrap_or(&self.statics)
            .deprecated
            .get(name)
            .copied()
            .unwrap_or(0);
        self.deprecated(at, name, note);
    }
    pub(super) fn discard_value(&mut self, e: Expr) -> Result<()> {
        if e.must_use != 0 {
            self.note(
                e.call_at as usize,
                e.must_use,
                "discarded result of nodiscard call".into(),
            );
        }
        self.load(e)?;
        self.emit(Pop);
        Ok(())
    }
    pub(super) fn function_attrs(
        &mut self,
        id: usize,
        attrs: Attrs,
        earlier: bool,
    ) -> Result<Attrs> {
        let prior = self.marks.functions.get(&id).copied().unwrap_or_default();
        if earlier && attrs.has(NORETURN) && !prior.has(NORETURN) {
            return Err(self.err("noreturn must appear on the first declaration"));
        }
        let attrs = prior.merge(attrs);
        if attrs.bits != 0 {
            self.marks.functions.insert(id, attrs);
        }
        Ok(attrs)
    }
    // Follow only reachable edges. A call to another noreturn function
    // and a constant infinite loop do not reach the implicit return.
    pub(super) fn may_return(&self) -> bool {
        let ops = &self.f.ops;
        let mut labels = alloc::vec![0;self.f.labels];
        for (i, op) in ops.iter().enumerate() {
            if let Label(l) = *op {
                labels[l] = i;
            }
        }
        let mut seen = alloc::vec![false;ops.len()];
        let mut work = alloc::vec![0];
        while let Some(mut i) = work.pop() {
            loop {
                if i == ops.len() {
                    return true;
                }
                if core::mem::replace(&mut seen[i], true) {
                    break;
                }
                match ops[i] {
                    Ret | RetCopy(_) => return true,
                    Trap(Sys::Exit | Sys::Restore | Sys::ThreadExit) => break,
                    Direct(id, _, _)
                        if self
                            .marks
                            .functions
                            .get(&id)
                            .is_some_and(|a| a.has(NORETURN | SPEC_NORETURN)) =>
                    {
                        break;
                    }
                    Dispatch(t) => {
                        work.extend(self.f.tables[t].targets().map(|l| labels[l]));
                        break;
                    }
                    Jump(l) => {
                        i = labels[l];
                        continue;
                    }
                    Jz(l) => match i.checked_sub(1).map(|p| ops[p]) {
                        Some(Kst(0)) => {
                            i = labels[l];
                            continue;
                        }
                        Some(Kst(_)) => {}
                        _ => work.push(labels[l]),
                    },
                    _ => {}
                }
                i += 1;
            }
        }
        false
    }
}
