//! Language edition and extension diagnostics are independent. The same
//! rules drive both front ends and the public library API.
use crate::{Diagnostic, Result, error};
use alloc::{format, vec::Vec};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Standard {
    #[default]
    C89,
    C99,
    C11,
    C17,
    C23,
}

impl Standard {
    pub const ALL: [Self; 5] = [Self::C89, Self::C99, Self::C11, Self::C17, Self::C23];
    pub const fn name(self) -> &'static str {
        match self {
            Self::C89 => "c89",
            Self::C99 => "c99",
            Self::C11 => "c11",
            Self::C17 => "c17",
            Self::C23 => "c23",
        }
    }
    pub const fn version(self) -> Option<&'static str> {
        Some(match self {
            Self::C89 => return None,
            Self::C99 => "199901L",
            Self::C11 => "201112L",
            Self::C17 => "201710L",
            Self::C23 => "202311L",
        })
    }
    pub fn supports(self, feature: Feature) -> bool {
        feature.since().is_some_and(|s| self >= s) && feature.removed().is_none_or(|s| self < s)
    }
    pub(crate) fn keyword(self, s: &str) -> bool {
        self >= Self::C99
            && matches!(
                s,
                "inline" | "restrict" | "_Bool" | "_Complex" | "_Imaginary"
            )
            || self >= Self::C11
                && matches!(
                    s,
                    "_Static_assert"
                        | "_Alignof"
                        | "_Alignas"
                        | "_Noreturn"
                        | "_Generic"
                        | "_Thread_local"
                        | "_Atomic"
                )
            || self >= Self::C23
                && matches!(
                    s,
                    "static_assert"
                        | "alignof"
                        | "alignas"
                        | "bool"
                        | "true"
                        | "false"
                        | "nullptr"
                        | "constexpr"
                        | "thread_local"
                        | "typeof"
                        | "typeof_unqual"
                        | "_BitInt"
                )
    }
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Extensions {
    #[default]
    Reject,
    Warn,
    Gnu,
}
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dialect {
    pub standard: Standard,
    pub extensions: Extensions,
}
impl Dialect {
    pub const fn strict(standard: Standard) -> Self {
        Self {
            standard,
            extensions: Extensions::Reject,
        }
    }
    pub fn permits(self, f: Feature) -> bool {
        self.standard.supports(f) || self.extensions != Extensions::Reject
    }
    pub(crate) fn check(self, f: Feature, at: usize, warnings: &mut Vec<Diagnostic>) -> Result<()> {
        if self.standard.supports(f) || self.extensions == Extensions::Gnu {
            return Ok(());
        }
        let message = if f.removed().is_some_and(|s| self.standard >= s) {
            format!(
                "{} was removed in {:?}",
                f.description(),
                f.removed().unwrap_or(self.standard)
            )
        } else if self.extensions == Extensions::Reject {
            format!("{} is not {:?}", f.description(), self.standard)
        } else {
            format!("{} is an extension to {:?}", f.description(), self.standard)
        };
        if self.extensions == Extensions::Reject {
            return Err(error(at, message));
        }
        warnings.push(error(at, message));
        Ok(())
    }
}

/// Options can appear in either order on both host and guest.
#[derive(Default)]
pub struct LanguageOptions {
    standard: Standard,
    gnu: bool,
    pedantic: bool,
}
impl LanguageOptions {
    pub fn parse(&mut self, arg: &str) -> Result<bool> {
        if arg == "-pedantic-errors" {
            self.pedantic = true;
            return Ok(true);
        }
        let value = if arg == "-ansi" {
            "c89"
        } else if let Some(s) = arg.strip_prefix("-std=") {
            s
        } else {
            return Ok(false);
        };
        let (gnu, n) = if let Some(n) = value.strip_prefix("gnu") {
            (true, n)
        } else if let Some(n) = value.strip_prefix('c') {
            (false, n)
        } else {
            return Err(error(0, format!("unknown C standard '{value}'")));
        };
        self.standard = match n {
            "89" | "90" => Standard::C89,
            "99" => Standard::C99,
            "11" => Standard::C11,
            "17" | "18" => Standard::C17,
            "23" | "2x" => Standard::C23,
            _ => return Err(error(0, format!("unknown C standard '{value}'"))),
        };
        self.gnu = gnu;
        Ok(true)
    }
    pub fn dialect(&self) -> Dialect {
        Dialect {
            standard: self.standard,
            extensions: if self.pedantic {
                Extensions::Reject
            } else if self.gnu {
                Extensions::Gnu
            } else {
                Extensions::Warn
            },
        }
    }
}

macro_rules! features {
    ($($id:ident => ($label:literal,$since:expr,$end:expr)),+ $(,)?)=>{
        #[derive(Debug,Clone,Copy,PartialEq,Eq)]
        pub enum Feature{$($id),+}
        impl Feature{
            pub const ALL:&'static [Self]=&[$(Self::$id),+];
            pub const fn description(self)->&'static str{match self{$(Self::$id=>$label),+}}
            pub const fn since(self)->Option<Standard>{match self{$(Self::$id=>$since),+}}
            pub const fn removed(self)->Option<Standard>{match self{$(Self::$id=>$end),+}}
        }
    }
}
use Standard::*;
features! {
    ImplicitInt=>("implicit int",Some(C89),Some(C99)),
    ImplicitCall=>("implicit function declaration",Some(C89),Some(C99)),
    OldParameters=>("old-style parameter list",Some(C89),Some(C23)),
    Trigraphs=>("trigraphs",Some(C89),Some(C23)),
    FunctionName=>("__func__",Some(C99),None),
    InlineRestrict=>("inline and restrict",Some(C99),None),
    LineComment=>("// comment",Some(C99),None),
    VariadicMacro=>("variadic macro",Some(C99),None),
    LongLong=>("long long",Some(C99),None),
    Boolean=>("_Bool",Some(C99),None),
    MixedDeclarations=>("declaration after a statement",Some(C99),None),
    VariableArray=>("variable length array",Some(C99),None),
    ForDeclaration=>("declaration in for loop",Some(C99),None),
    CompoundLiteral=>("compound literal",Some(C99),None),
    Designator=>("designated initializer",Some(C99),None),
    Generic=>("_Generic selection",Some(C11),None),
    StaticAssert=>("_Static_assert",Some(C11),None),
    Alignas=>("_Alignas",Some(C11),None),
    Alignof=>("_Alignof",Some(C11),None),
    Typeof=>("typeof and typeof_unqual",Some(C23),None),
    Warning=>("#warning",Some(C23),None),
    ModernKeywords=>("C23 keywords",Some(C23),None),
    BinaryLiteral=>("binary integer literal",Some(C23),None),
    Separator=>("digit separator",Some(C23),None),
    EmptyInitializer=>("empty initializer",Some(C23),None),
    Elifdef=>("#elifdef or #elifndef",Some(C23),None),
    StatementExpression=>("statement expression",None,None),
    BuiltinExpect=>("__builtin_expect",None,None),
}
