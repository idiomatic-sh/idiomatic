//! Contract for reading and decoding Rust numeric literals.

use super::types::{DecodedNumber, LiteralNumber};
use crate::domain::syntax::types::LexemeText;
use ryo_language::{Position, Tree};

/// Operations reading stored numeric properties and decoding raw Rust numeric literal tokens.
pub(crate) trait NumericLiterals {
    /// Batch writer bound to the selected worker.
    type Writer<'i, I: ryo_language::Instruments + 'i>: WriteNumbers;

    /// Borrow the kit only when reading numeric rows.
    fn writer<'i, I>(&self, instruments: &'i I) -> Self::Writer<'i, I>
    where
        I: ryo_language::Instruments;

    /// Reads the stored kind, value, and exactness of a literal node at `at`.
    fn stored<'a>(&self, tree: &Tree<'a>, at: Position) -> LiteralNumber<'a>;

    /// Decodes a raw Rust integer or floating-point token into its numeric value and suffix.
    fn decoded<'a>(&self, written: LexemeText<'a>) -> Option<DecodedNumber<'a>>;
}

/// Stream stored numeric facts after parsing.
pub(crate) trait WriteNumbers {
    /// Write stored numbers in syntax order and report unread numbers.
    fn numeric_literal_rows(
        &self,
        file: crate::domain::file_view::types::FileParts<'_>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::NumericLiteralRow>,
    );
}
