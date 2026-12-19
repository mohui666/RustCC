//! Lexical floating-point environment for C23 7.6.1 and 7.6.2.
//! The interpreter and native targets share the same rounding-mode encoding.
use super::*;
use crate::compiler::ir::float::{DOWN, UP, ZERO};

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(super) struct State {
    pub(super) round: Option<i64>,
    access: bool,
}
#[derive(Default)]
pub(super) struct Environment {
    pub(super) state: State,
    pub(super) changes: Vec<(usize, State)>,
}
impl Environment {
    pub(super) fn start_function(&mut self) {
        self.changes.clear();
        if self.state != State::default() {
            self.changes.push((0, self.state))
        }
    }
}

impl Compiler {
    pub(super) fn fp_pragmas(&mut self) -> bool {
        let before = self.i;
        while let Some(pragma) = self.s().strip_prefix("\n#pragma STDC ") {
            if let Some(round) = pragma.strip_prefix("FENV_ROUND ") {
                self.fp.state.round = match round.trim_end() {
                    "FE_DOWNWARD" => Some(DOWN),
                    "FE_UPWARD" => Some(UP),
                    "FE_TOWARDZERO" => Some(ZERO),
                    "FE_TONEAREST" => Some(0),
                    _ => None,
                };
            } else {
                self.fp.state.access = pragma.trim_end() == "FENV_ACCESS ON";
            }
            self.i += 1;
        }
        self.i != before
    }
    pub(super) fn enter_fp_scope(&mut self) {
        let outer = self.fp.state;
        self.scope().outer_fp = outer;
        if self.fp_pragmas() && outer != self.fp.state {
            self.fp.changes.push((self.f.ops.len(), self.fp.state));
        }
    }
    pub(super) fn exit_fp_scope(&mut self) {
        let outer = self.scope().outer_fp;
        if self.fp.state != outer {
            self.fp.state = outer;
            self.fp.changes.push((self.f.ops.len(), outer));
        }
    }
    // Calls made through pointers or parenthesized names use the caller's
    // dynamic environment. Only direct unsuppressed standard invocations
    // in Table 7.1 get a scoped change, after argument evaluation.
    pub(super) fn emit_call(&mut self, op: Op, callee: usize, generic: bool) -> Result<()> {
        if let Some(round) = self.fp.state.round
            && let Direct(id, _, _) = op
            && id < self.builtin_count
            && (generic
                || self.ts[callee].s == self.module.funcs[id].name && !self.ts[callee].suppressed)
            && standard_rounding_call(&self.module.funcs[id].name)
        {
            self.rounded(op, round)?;
        } else {
            self.emit(op)
        }
        Ok(())
    }
    pub(super) fn emit_with_fp(&mut self, op: Op, fp: State) -> Result<()> {
        let affected = match op {
            Cast(a, b) => a.real() || b.real(),
            Bin(_, k) => k.real(),
            SquareRoot => true,
            Direct(id, _, _) if fp.round.is_some() => matches!(
                self.module.funcs[id].name.as_str(),
                "__rcc_wide_float" | "__rcc_cprod" | "__rcc_cquot"
            ),
            _ => false,
        };
        if affected {
            if let Some(mode) = fp.round {
                return self.rounded(op, mode);
            }
            if fp.access {
                // The active dynamic mode and exception flags are observable.
                // Keep constant operands from being folded by the optimizer.
                self.f.volatile = true;
                self.emit(Volatile);
            }
        }
        self.emit(op);
        Ok(())
    }
    // Each affected operation saves only the direction and merges it back
    // with the resulting flags. Branches, early returns and nested calls
    // therefore cannot leak a constant mode into surrounding code.
    fn rounded(&mut self, op: Op, mode: i64) -> Result<()> {
        if self.f.round_slot == 0 {
            self.f.round_slot = self.slot(8)?;
        }
        let slot = self.f.round_slot;
        self.f.volatile = true;
        self.f.ops.extend([
            Addr(slot),
            Trap(Sys::GetFp),
            Store(K::I),
            Kst(!ZERO),
            Bin(B::And, K::I),
            Kst(mode),
            Bin(B::Or, K::I),
            Trap(Sys::SetFp),
            Pop,
            op,
            Trap(Sys::GetFp),
            Kst(!ZERO),
            Bin(B::And, K::I),
            Local(slot, K::I),
            Kst(ZERO),
            Bin(B::And, K::I),
            Bin(B::Or, K::I),
            Trap(Sys::SetFp),
            Pop,
        ]);
        Ok(())
    }
}

pub(in crate::compiler) fn standard_rounding_call(name: &str) -> bool {
    if matches!(
        name,
        "atof"
            | "strfromd"
            | "strfromf"
            | "strfroml"
            | "strtod"
            | "strtof"
            | "strtold"
            | "wcstod"
            | "wcstof"
            | "wcstold"
            | "fadd"
            | "fsub"
            | "fmul"
            | "fdiv"
            | "ffma"
            | "fsqrt"
    ) {
        return true;
    }
    let io = name.strip_prefix('v').unwrap_or(name);
    if matches!(
        io,
        "printf"
            | "fprintf"
            | "sprintf"
            | "snprintf"
            | "scanf"
            | "fscanf"
            | "sscanf"
            | "wprintf"
            | "fwprintf"
            | "swprintf"
            | "wscanf"
            | "fwscanf"
            | "swscanf"
    ) {
        return true;
    }
    let math = |s: &str| {
        matches!(
            s,
            "acos"
                | "acospi"
                | "asin"
                | "asinpi"
                | "atan"
                | "atan2"
                | "atan2pi"
                | "atanpi"
                | "cos"
                | "cospi"
                | "sin"
                | "sinpi"
                | "tan"
                | "tanpi"
                | "acosh"
                | "asinh"
                | "atanh"
                | "cosh"
                | "sinh"
                | "tanh"
                | "exp"
                | "exp10"
                | "exp10m1"
                | "exp2"
                | "exp2m1"
                | "expm1"
                | "log"
                | "log10"
                | "log10p1"
                | "log1p"
                | "log2"
                | "log2p1"
                | "logp1"
                | "scalbn"
                | "scalbln"
                | "ldexp"
                | "cbrt"
                | "compoundn"
                | "hypot"
                | "pow"
                | "pown"
                | "powr"
                | "rootn"
                | "rsqrt"
                | "sqrt"
                | "erf"
                | "erfc"
                | "lgamma"
                | "tgamma"
                | "rint"
                | "nearbyint"
                | "lrint"
                | "llrint"
                | "fdim"
                | "fma"
        )
    };
    math(name)
        || name.strip_suffix(['f', 'l']).is_some_and(math)
        || name.strip_suffix('l').is_some_and(|n| {
            matches!(
                n,
                "fadd"
                    | "dadd"
                    | "fsub"
                    | "dsub"
                    | "fmul"
                    | "dmul"
                    | "fdiv"
                    | "ddiv"
                    | "ffma"
                    | "dfma"
                    | "fsqrt"
                    | "dsqrt"
            )
        })
}
