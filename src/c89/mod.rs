pub mod ir;
mod library;
pub mod native;
mod parser;
pub mod pp;
mod types;
#[cfg(not(target_os = "none"))]
pub mod vm;

use crate::Result;
use alloc::vec::Vec;
pub fn build(mut units: Vec<Vec<pp::Word>>, check: bool) -> Result<ir::Module> {
    let (prefix, bodies) = library::select(&units, library::Selection::Source)?;
    let mut compiler = parser::Compiler::default();
    compiler.prelude(prefix)?;
    for unit in units.drain(..) {
        compiler.unit(unit)?;
    }
    for body in bodies {
        compiler.unit(library::runtime_tokens(body)?)?;
    }
    compiler.finish(check)
}
