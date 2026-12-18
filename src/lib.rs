//! Freestanding C compiler, shared by the host driver and RustLinux.
#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;
#[cfg(not(target_os = "none"))]
extern crate std;
mod c89;
mod standard;
use alloc::{format, string::String, vec::Vec};
pub use standard::{Dialect, Extensions, Feature, LanguageOptions, Standard};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Linux,
    RustLinux,
}

#[derive(Debug)]
pub struct Diagnostic {
    pub offset: usize,
    pub message: String,
}
impl Diagnostic {
    pub fn render(&self, path: &str, source: &str) -> String {
        self.render_as(path, source, "error")
    }
    pub fn render_as(&self, path: &str, source: &str, kind: &str) -> String {
        let before = source.get(..self.offset).unwrap_or(source);
        let line = before.bytes().filter(|&b| b == 10).count() + 1;
        let prefix = before.rsplit('\n').next().unwrap_or("");
        let col = prefix.chars().count() + 1;
        let row = source.lines().nth(line - 1).unwrap_or("");
        let pad: String = prefix
            .chars()
            .map(|c| if c == '\t' { c } else { ' ' })
            .collect();
        format!(
            "{path}:{line}:{col}: {kind}: {}\n{row}\n{pad}^",
            self.message
        )
    }
}
type Result<T> = core::result::Result<T, Diagnostic>;
fn error(offset: usize, msg: impl Into<String>) -> Diagnostic {
    Diagnostic {
        offset,
        message: msg.into(),
    }
}

pub struct Program(c89::ir::Module);
#[cfg(not(target_os = "none"))]
pub use c89::native::object::{link, link_with_warnings, relocatable, relocatable_with_warnings};
pub use c89::pp::{Preprocessor, Word};
pub fn analyze(source: &str) -> Result<Program> {
    analyze_with(source, Dialect::default())
}
pub fn analyze_with(source: &str, dialect: Dialect) -> Result<Program> {
    let mut pp = Preprocessor::new(dialect)?;
    let mut p = build_units(alloc::vec![pp.process(source, "input.c", 0)?], false)?;
    pp.warnings.append(&mut p.0.warnings);
    p.0.warnings = pp.warnings;
    Ok(p)
}
pub fn build_units(units: Vec<Vec<Word>>, check: bool) -> Result<Program> {
    Ok(Program(c89::build(units, check)?))
}
impl Program {
    pub fn take_warnings(&mut self) -> Vec<Diagnostic> {
        core::mem::take(&mut self.0.warnings)
    }
    pub fn optimize(&mut self) {
        for f in &mut self.0.funcs {
            f.optimize();
        }
    }
    /// Inline short scalar functions whose arguments are consumed exactly
    /// once, in order. Arguments are already evaluated in stack order.
    #[cfg(not(target_os = "none"))]
    pub fn optimize_size_and_calls(&mut self) {
        use c89::ir::Op::*;
        self.optimize();
        let bodies: Vec<_> = self
            .0
            .funcs
            .iter()
            .map(|func| {
                let n = func.params;
                let end = func.ops.iter().position(|x| matches!(x, Ret))?;
                if end < n || end > 12 {
                    return None;
                }
                let (args, body) = func.ops[..end].split_at(n);
                if !args
                    .iter()
                    .enumerate()
                    .all(|(i, op)| matches!(op,Local(pos,_) if *pos==(i+1)*8))
                {
                    return None;
                }
                if !body
                    .iter()
                    .all(|op| matches!(op, Kst(_) | Bin(..) | Cast(..)))
                {
                    return None;
                }
                Some((n, body.to_vec()))
            })
            .collect();
        for f in &mut self.0.funcs {
            let mut replaced = false;
            for op in core::mem::take(&mut f.ops) {
                if let Direct(id, n) = op
                    && let Some((arity, body)) = &bodies[id]
                    && *arity == n
                {
                    f.ops.extend_from_slice(body);
                    replaced = true;
                } else {
                    f.ops.push(op);
                }
            }
            if replaced {
                f.optimize();
            }
        }
    }
    pub fn executable(&self, target: Target) -> Result<Vec<u8>> {
        c89::native::emit(&self.0, target)
    }
    #[cfg(not(target_os = "none"))]
    pub fn run(&self) -> Result<(i32, Vec<u8>)> {
        self.run_with_args(&[String::from("a.out")])
    }
    #[cfg(not(target_os = "none"))]
    pub fn run_with_args(&self, argv: &[String]) -> Result<(i32, Vec<u8>)> {
        c89::vm::run(&self.0, argv)
    }
    #[cfg(not(target_os = "none"))]
    pub fn ir(&self) -> String {
        format!("{:#?}", self.0)
    }
}
pub fn compile(source: &str, target: Target) -> Result<Vec<u8>> {
    let mut program = analyze(source)?;
    program.optimize();
    program.executable(target)
}
