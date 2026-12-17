//! Freestanding C compiler, shared by the host driver and RustLinux.
#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;
use alloc::{format, string::String, vec::Vec};
mod elf;
mod ir;
mod lex;
mod parse;
#[cfg(not(target_os = "none"))]
mod vm;
mod x86;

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
            "{path}:{line}:{col}: error: {}\n{row}\n{pad}^",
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

pub struct Program<'s>(ir::Module<'s>);
pub fn analyze(source: &str) -> Result<Program<'_>> {
    if source.len() > 65536 {
        return Err(error(0, "input exceeds 64 KiB"));
    }
    let tokens = lex::scan(source)?;
    let mut module = parse::parse(&tokens)?;
    module.resolve()?;
    Ok(Program(module))
}
impl Program<'_> {
    pub fn optimize(&mut self) {
        self.0.fold();
    }
    pub fn executable(&self, target: Target) -> Result<Vec<u8>> {
        let code = x86::emit(&self.0, target)?;
        Ok(elf::executable(&code))
    }
    #[cfg(not(target_os = "none"))]
    pub fn run(&self) -> Result<(i32, Vec<u8>)> {
        vm::run(&self.0)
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
