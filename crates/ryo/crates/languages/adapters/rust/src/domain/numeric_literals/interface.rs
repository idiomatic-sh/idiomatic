//! Contract for reading and decoding Rust numeric literals.

use super::types::{DecodedNumber, LiteralNumber};
use crate::domain::syntax::types::LexemeText;
use ryo_language::{Position, Tree};

/// Operations reading stored numeric properties and decoding raw Rust numeric literal tokens.
pub(crate) trait NumericLiterals {
    /// Reads the stored kind, value, and exactness of a literal node at `at`.
    fn stored<'a>(&self, tree: &Tree<'a>, at: Position) -> LiteralNumber<'a>;

    /// Decodes a raw Rust integer or floating-point token into its numeric value and suffix.
    fn decoded<'a>(&self, written: LexemeText<'a>) -> Option<DecodedNumber<'a>>;
}
