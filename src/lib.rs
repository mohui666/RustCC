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
    /// Inline small scalar functions and simplify the resulting control flow.
    pub fn optimize_size_and_calls(&mut self) {
        self.optimize();
        self.0.inline_calls();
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
