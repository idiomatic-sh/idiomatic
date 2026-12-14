//! Assemble the JSON vocabulary and convert between grammar and tree codes.

use super::SyntaxServicePort;
use super::types::{Field, Kind};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::NameText;
use strum::IntoEnumIterator as _;

ryo_language::kinds!(pub(crate) Kind { Node(Node), Token(Token), Extra(Extra) } unknown Kind::Extra(Extra::Error));

/// Builds the ordered names under the registering worker's instruments.
pub(super) struct SyntaxService<I> {
    /// Measures collection of the kind names.
    instruments: I,
}

impl<I: ryo_language::Instruments> SyntaxService<I> {
    /// Bind the registering worker.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: ryo_language::Instruments> SyntaxServicePort for SyntaxService<I> {
    fn vocabulary(&self) -> ryo_language::WalkVocabulary {
        ryo_language::WalkVocabulary {
            kinds: kind_names(&self.instruments),
            fields: ryo_language::FieldNames(Field::iter().map(NameText::from).collect()),
            fixed: ryo_language::FixedNames(Vec::new()),
        }
    }
}
