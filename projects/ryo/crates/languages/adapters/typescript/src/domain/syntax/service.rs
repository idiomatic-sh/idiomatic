//! The vocabulary and syntax flags of the provider's selected TypeScript grammar.

use super::constants::{DOC_OPEN, EMPTY_BLOCK};
use super::interface::{Syntax, SyntaxFlags};
use super::types::{Kind, PatternNode};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::{Flag, KindBits, NameText, TextCarriage, WalkKinds};

ryo_language::kinds!(pub Kind { Node(Node), Token(Token), Extra(Extra), Pattern(PatternNode) } unknown Kind::Extra(Extra::Error));

/// Grammar operations bound to the linked provider.
#[derive(Clone, Debug)]
pub(crate) struct SyntaxService<I> {
    /// Records vocabulary construction on the selected worker.
    instruments: I,
}

impl<I: ryo_language::Instruments> SyntaxService<I> {
    /// Bind the grammar to the provider kit.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: ryo_language::Instruments> Syntax for SyntaxService<I> {
    fn names(&self) -> WalkKinds {
        kind_names(&self.instruments)
    }
    fn spells(&self, kind: KindBits) -> TextCarriage {
        match kind_of(kind) {
            Kind::Token(_) | Kind::Extra(_) => TextCarriage::Carries,
            Kind::Node(_) | Kind::Pattern(_) => TextCarriage::Omitted,
        }
    }
}

impl<I: ryo_language::Instruments> SyntaxFlags for SyntaxService<I> {
    fn documentation_of(&self, raw: NameText<'_>) -> Flag {
        let raw = <&str>::from(raw);
        if raw.starts_with(DOC_OPEN) && raw != EMPTY_BLOCK {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    fn syntax_flag(&self, flag: NameText<'_>) -> Flag {
        if <&str>::from(flag) == super::constants::RAISED_FLAG {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }
}
