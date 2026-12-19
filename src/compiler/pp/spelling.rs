//! Token text is copied often during preprocessing. Keep common short
//! spellings directly in the token and share longer, immutable ones.
use alloc::{string::String, sync::Arc};
use core::{fmt, ops::Deref};

const SHORT: usize = 14;
#[derive(Clone)]
enum Storage {
    Fixed(&'static &'static str),
    Inline(u8, [u8; SHORT]),
    Shared(Arc<String>),
    Digraph(&'static (&'static str, &'static str)),
    Universal(Arc<(String, String)>),
}

#[derive(Clone)]
pub struct Spelling(Storage);

impl Spelling {
    /// Lexical equality in macro definitions and token pasting use
    /// the original spelling. Parsing uses the canonical token instead.
    pub fn original(&self) -> &str {
        match &self.0 {
            Storage::Digraph(pair) => pair.0,
            Storage::Universal(pair) => &pair.0,
            _ => self.as_str(),
        }
    }
    pub(super) fn universal(raw: &str, name: String) -> Self {
        Self(Storage::Universal(Arc::new((raw.into(), name))))
    }
    pub(super) fn punctuator(s: &str) -> Self {
        let pair = match s {
            "<:" => &("<:", "["),
            ":>" => &(":>", "]"),
            "<%" => &("<%", "{"),
            "%>" => &("%>", "}"),
            "%:" => &("%:", "#"),
            "%:%:" => &("%:%:", "##"),
            _ => return s.into(),
        };
        Self(Storage::Digraph(pair))
    }
    fn fixed(s: &str) -> Option<&'static &'static str> {
        macro_rules! names {
            ($($name:literal),*)=>{match s{$($name=>Some(&$name),)*_=>None}}
        }
        if s.len() == 1 {
            names!(
                "(", ")", "{", "}", "[", "]", "<", ">", "=", "+", "-", "*", "/", "%", "^", "!",
                "|", "&", "~", "?", ":", ".", ",", ";", "#", "0", "1", "2", "3", "4", "5", "6",
                "7", "8", "9", "_", "a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l",
                "m", "n", "o", "p", "q", "r", "s", "t", "u", "v", "w", "x", "y", "z", "A", "B",
                "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O", "P", "Q", "R",
                "S", "T", "U", "V", "W", "X", "Y", "Z"
            )
        } else if s
            .as_bytes()
            .first()
            .is_some_and(|&b| b.is_ascii_alphabetic() || b == b'_')
        {
            crate::standard::keyword(s)
        } else {
            names!(
                "...", "<<=", ">>=", "##", "->", "++", "--", "<<", ">>", "<=", ">=", "==", "!=",
                "&&", "||", "+=", "-=", "*=", "/=", "%=", "^=", "&=", "|="
            )
        }
    }
    fn short(s: &str) -> Self {
        let mut bytes = [0; SHORT];
        bytes[..s.len()].copy_from_slice(s.as_bytes());
        Self(Storage::Inline(s.len() as u8, bytes))
    }
    pub fn as_str(&self) -> &str {
        match &self.0 {
            Storage::Fixed(text) => text,
            Storage::Inline(n, bytes) => core::str::from_utf8(&bytes[..*n as usize]).unwrap(),
            Storage::Shared(s) => s,
            Storage::Digraph(pair) => pair.1,
            Storage::Universal(pair) => &pair.1,
        }
    }
}
impl From<&str> for Spelling {
    fn from(s: &str) -> Self {
        if let Some(text) = Self::fixed(s) {
            Self(Storage::Fixed(text))
        } else if s.len() <= SHORT {
            Self::short(s)
        } else {
            Self(Storage::Shared(Arc::new(s.into())))
        }
    }
}
impl From<String> for Spelling {
    fn from(s: String) -> Self {
        if s.len() <= SHORT {
            Self::short(&s)
        } else {
            Self(Storage::Shared(Arc::new(s)))
        }
    }
}
impl Deref for Spelling {
    type Target = str;
    fn deref(&self) -> &str {
        self.as_str()
    }
}
impl AsRef<str> for Spelling {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}
impl<T: AsRef<str>> PartialEq<T> for Spelling {
    fn eq(&self, rhs: &T) -> bool {
        self.as_str() == rhs.as_ref()
    }
}
impl fmt::Debug for Spelling {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.as_str().fmt(f)
    }
}
impl fmt::Display for Spelling {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.as_str().fmt(f)
    }
}
