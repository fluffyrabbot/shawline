//! The built-in names that can appear as a call word (SPEC §9).

use crate::bytecode::Prim;

/// The empty list's Shavian name.
pub const EMPTY_LIST_NAME: &str = "𐑯𐑦𐑤";

/// A built-in named by a call word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Builtin {
    /// A single-letter primitive with a mirror.
    Primitive(Prim),
    /// The empty list, a constant that can also be boxed.
    EmptyList,
}

impl Builtin {
    /// Classifies a name without its namer dot. Unknown and reserved names
    /// with no assigned built-in return `None`.
    pub fn named(word: &str) -> Option<Self> {
        let mut letters = word.chars();
        match (letters.next(), letters.next()) {
            (Some(letter), None) => Prim::from_letter(letter).map(Self::Primitive),
            _ if word == EMPTY_LIST_NAME => Some(Self::EmptyList),
            _ => None,
        }
    }

    /// The number of inputs and outputs.
    pub const fn arity(self) -> (u8, u8) {
        match self {
            Self::Primitive(primitive) => primitive.arity(),
            Self::EmptyList => (0, 1),
        }
    }

    /// The short English description used by the palette.
    pub const fn gloss(self) -> &'static str {
        match self {
            Self::Primitive(primitive) => primitive.gloss(),
            Self::EmptyList => "empty list",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_only_complete_builtin_names() {
        for primitive in Prim::ALL {
            assert_eq!(Builtin::named(&primitive.letter().to_string()), Some(Builtin::Primitive(primitive)));
        }
        let empty = Builtin::named("𐑯𐑦𐑤").unwrap();
        assert_eq!((empty, empty.arity(), empty.gloss()), (Builtin::EmptyList, (0, 1), "empty list"));
        for word in ["", "𐑣", "𐑐𐑐", "·𐑯𐑦𐑤", "𐑯𐑦𐑤𐑐"] {
            assert_eq!(Builtin::named(word), None);
        }
    }
}
