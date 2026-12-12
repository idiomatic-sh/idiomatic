//! The `numeric_literals` concept's interface.

use super::types::NumberFacts;
use crate::domain::model::types::TextBuffer;
use crate::domain::model_names::types::FixedWords;
use crate::domain::node::types::SyntaxFile;
use ryo_language::Position;

/// The `numeric_literals` concept interface.
pub(crate) trait NumericLiterals {
    /// Batch writer bound to the requesting worker.
    type Writer<'i, I: ryo_language::Instruments + 'i>: WriteNumericLiterals;

    /// Borrow the kit once for a complete file request.
    fn writer<'i, I>(&self, instruments: &'i I) -> Self::Writer<'i, I>
    where
        I: ryo_language::Instruments;

    /// What the number at `id` is, its value written into `value`: an integer's decimal digits, a float's binary64 text. None for a
    /// complex number and for any other node.
    fn number(
        &self,
        file: &SyntaxFile<'_>,
        id: Position,
        value: &mut TextBuffer,
    ) -> Option<NumberFacts>;

    /// Write the canonical decimal value from Ruff's parsed integer. Ruff retains
    /// the radix-prefixed token as its payload when the integer exceeds u64.
    fn integer_text(&self, integer: &ruff_python_ast::Int, out: &mut TextBuffer) -> Option<()>;
}

/// Stream the requested facts in syntax order.
pub(crate) trait WriteNumericLiterals {
    /// Emit the complete result of one file request.
    fn numeric_literal_rows(
        &self,
        syntax: &SyntaxFile<'_>,
        memo: &mut FixedWords,
        value: &mut TextBuffer,
        words: &mut ryo_language::Dictionary,
        rows: &mut impl ryo_language::Rows<ryo_language::NumericLiteralRow>,
    );
}
