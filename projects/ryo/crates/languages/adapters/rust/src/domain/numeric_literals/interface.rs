//! Contract for reading and decoding Rust numeric literals.

use super::types::{DecodedNumber, LiteralNumber};
use crate::domain::syntax::types::LexemeText;
use ryo_language::{Dictionary, Position, Rows, Tree};

/// Decode raw Rust numeric literal tokens.
pub(crate) trait NumericLiterals {
    /// The relation writer for properties produced by this decoder.
    type Writer<
        V: crate::domain::file_view::interface::ReadFile,
        I: ryo_language::Instruments,
        L: ryo_language::Decoded,
        T: ryo_language::SymbolTable,
        C: ryo_language::Cells,
    >: WriteNumbers;

    /// Decodes a raw Rust integer or floating-point token into its numeric value and suffix.
    fn decoded<'a>(&self, written: LexemeText<'a>) -> Option<DecodedNumber<'a>>;
}

/// Stream stored numeric facts after parsing.
pub(crate) trait WriteNumbers {
    /// Interpret the numeric properties recorded at a literal node.
    fn stored<'a>(&self, tree: &Tree<'a>, at: Position) -> LiteralNumber<'a>;
    /// Determine whether the recorded value preserves every significant digit.
    fn exactness(
        &self,
        tree: &Tree<'_>,
        at: Position,
        kind: ryo_language::NameText<'_>,
        value: ryo_language::NameText<'_>,
    ) -> ryo_language::Flag;

    /// Write stored numbers in syntax order and report unread numbers.
    fn numeric_literal_rows(
        &self,
        file: crate::domain::file_view::types::FileParts<'_>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl Rows<ryo_language::NumericLiteralRow>,
    );
}
