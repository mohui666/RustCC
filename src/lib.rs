//! Freestanding C compiler, shared by the host driver and RustLinux.
#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;
#[cfg(not(target_os = "none"))]
extern crate std;
mod compiler;
mod standard;
use alloc::{format, string::String, vec::Vec};
pub use standard::{STANDARD, VERSION, standard_option};

mod target;
pub use target::{Architecture, OperatingSystem, Target};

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
        self.render_at(path, source, kind, self.offset, 1)
    }
    fn render_at(
        &self,
        path: &str,
        source: &str,
        kind: &str,
        offset: usize,
        mut line: usize,
    ) -> String {
        let end = source.floor_char_boundary(offset.min(source.len()));
        let before = &source[..end];
        let mut start = 0;
        for (i, b) in before.bytes().enumerate() {
            if matches!(b, b'\r' | b'\n') {
                if b == b'\r' || i == 0 || before.as_bytes()[i - 1] != b'\r' {
                    line += 1;
                }
                start = i + 1;
            }
        }
        if start == 0 && before.starts_with('\u{feff}') {
            start = 3;
        }
        let prefix = &before[start..];
        let col = prefix.chars().count() + 1;
        let row = source[start..].split(['\r', '\n']).next().unwrap_or("");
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

pub struct Program(compiler::ir::Module);
#[cfg(not(target_os = "none"))]
pub use compiler::native::object::{
    link, link_with_warnings, relocatable, relocatable_with_warnings,
};
pub use compiler::pp::{Preprocessor, SourceMap, Word};
pub fn analyze(source: &str) -> Result<Program> {
    analyze_for_target(source, Target::DEFAULT)
}
pub fn analyze_for_target(source: &str, target: Target) -> Result<Program> {
    let mut pp = Preprocessor::for_target(target)?;
    let mut p = build_units(alloc::vec![pp.process(source, "input.c")?], false)?;
    pp.warnings.append(&mut p.0.warnings);
    p.0.warnings = pp.warnings;
    Ok(p)
}
pub fn build_units(units: Vec<Vec<Word>>, check: bool) -> Result<Program> {
    Ok(Program(compiler::build(units, check)?))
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
    pub fn optimize_size_and_calls(&mut self) {
        use compiler::ir::Op::*;
        self.optimize();
        let mut uses = alloc::vec![0usize;self.0.funcs.len()];
        for op in self.0.funcs.iter().flat_map(|f| &f.ops) {
            if let Direct(id, _, _) | Func(id) = *op {
                uses[id] += 1;
            }
        }
        let bodies: Vec<_> = self
            .0
            .funcs
            .iter()
            .enumerate()
            .map(|(id, func)| {
                let n = func.params;
                let end = func.ops.iter().position(|x| matches!(x, Ret))?;
                if func.volatile || func.returns_record || end < n || end > 14 {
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
                // A single-use memory wrapper can be replaced in place
                // without duplicating the vectorized implementation.
                if func.runtime && uses[id] == 1 && matches!(body, [Memory(_)]) {
                    return Some((n, body.to_vec()));
                }
                if !body.iter().all(|op| {
                    matches!(
                        op,
                        Kst(_)
                            | Bin(..)
                            | Immediate(..)
                            | Cast(..)
                            | Load(_)
                            | Offset(_)
                            | Global(_)
                            | LeadingZeros
                            | SquareRoot
                    )
                }) {
                    return None;
                }
                Some((n, body.to_vec()))
            })
            .collect();
        // Most functions do not contain an inlineable call. Preserve
        // their existing allocation and avoid re-copying the IR.
        let replacement = |op: &compiler::ir::Op| {
            let Direct(id, n, _) = *op else { return None };
            let (arity, body) = bodies[id].as_ref()?;
            (*arity == n as usize).then_some(body.as_slice())
        };
        for f in &mut self.0.funcs {
            let Some(first) = f.ops.iter().position(|op| replacement(op).is_some()) else {
                continue;
            };
            let previous = core::mem::take(&mut f.ops);
            f.ops.reserve_exact(previous.len());
            f.ops.extend_from_slice(&previous[..first]);
            for &op in &previous[first..] {
                if let Some(body) = replacement(&op) {
                    f.ops.extend_from_slice(body);
                } else {
                    f.ops.push(op);
                }
            }
            drop(previous);
            f.optimize();
        }
        self.0.propagate_arguments();
        self.0.fold_bit_loops();
        self.0.memoize_recursion();
        self.0.optimize_flow();
    }
    /// Emit a single image, reclaiming each function during code generation.
    pub fn into_executable(self, target: Target) -> Result<Vec<u8>> {
        compiler::native::emit_owned(self.0, target)
    }
    pub fn executable(&self, target: Target) -> Result<Vec<u8>> {
        compiler::native::emit(&self.0, target)
    }
    /// Run with captured output. The interpreter's default virtual CPU
    /// clock advances one tick per instruction, independently for each run.
    #[cfg(not(target_os = "none"))]
    pub fn run(&self) -> Result<(i32, Vec<u8>)> {
        self.run_with_args(&[String::from("a.out")])
    }
    #[cfg(not(target_os = "none"))]
    pub fn run_with_args(&self, argv: &[String]) -> Result<(i32, Vec<u8>)> {
        let mut output = Vec::new();
        let code = compiler::vm::run(&self.0, argv, Some(&mut output), None)?;
        Ok((code, output))
    }
    /// Interpret using the host's stdin, stdout and stderr. Unlike
    /// run_with_args, this preserves stream identity and flush timing.
    #[cfg(not(target_os = "none"))]
    pub fn run_interactive(&self, argv: &[String]) -> Result<i32> {
        compiler::vm::run(&self.0, argv, None, None)
    }
    /// Interpret with a process CPU clock in microseconds. The VM
    /// subtracts the starting reading and propagates -1 for unavailable time.
    #[cfg(not(target_os = "none"))]
    pub fn run_interactive_with_clock(&self, argv: &[String], clock: fn() -> i64) -> Result<i32> {
        compiler::vm::run(&self.0, argv, None, Some(clock))
    }
    #[cfg(not(target_os = "none"))]
    pub fn ir(&self) -> String {
        format!("{:#?}", self.0)
    }
}
pub fn compile(source: &str, target: Target) -> Result<Vec<u8>> {
    let mut program = analyze_for_target(source, target)?;
    program.optimize();
    program.executable(target)
}
