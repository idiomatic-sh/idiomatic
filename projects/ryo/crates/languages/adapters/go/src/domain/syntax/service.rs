//! The Go vocabulary service and the kind tables shared by tree writers and readers.

use super::interface::{ReadSyntax, Syntax};
use super::types::Kind;
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::{FileCompleteness, KindBits, SyntaxCompleteness, TextCarriage};

use strum::EnumCount as _;

/// Number of entries in the Go grammar table, including extras.
pub(crate) const KIND_COUNT: ryo_language::Count =
    ryo_language::count_from_le_bytes((Node::COUNT + Token::COUNT + Extra::COUNT).to_le_bytes());

ryo_language::kinds!(pub(crate) Kind { Node(Node), Token(Token), Extra(Extra) } unknown Kind::Token(Token::Illegal));

/// Grammar vocabulary for the linked provider.
#[derive(Debug)]
pub(crate) struct SyntaxService<I> {
    /// Instruments used to build the vocabulary.
    instruments: I,
}

impl<I: ryo_language::Instruments> SyntaxService<I> {
    /// Bind the vocabulary to the provider's kit.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: ryo_language::Instruments> Syntax for SyntaxService<I> {
    fn completeness<'f>(&self, tree: impl ReadSyntax<'f>) -> FileCompleteness {
        let coverage = if usize::from(tree.errors()) == 0 {
            SyntaxCompleteness::Complete
        } else {
            SyntaxCompleteness::Incomplete
        };
        FileCompleteness {
            syntax: coverage,
            lexical: coverage,
        }
    }
    fn names(&self) -> ryo_language::WalkKinds {
        kind_names(&self.instruments)
    }
    fn spells(&self, kind: KindBits) -> TextCarriage {
        if matches!(
            kind_of(kind),
            Kind::Token(_)
                | Kind::Extra(
                    Extra::Whitespace
                        | Extra::Error
                        | Extra::ModWord
                        | Extra::ModLParen
                        | Extra::ModRParen
                        | Extra::ModComment
                )
        ) {
            TextCarriage::Carries
        } else {
            TextCarriage::Omitted
        }
    }
}
