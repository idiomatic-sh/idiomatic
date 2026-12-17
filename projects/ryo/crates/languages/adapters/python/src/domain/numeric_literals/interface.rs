//! The `numeric_literals` concept's interface.
use super::types::NumberFacts;
use crate::domain::model::types::TextBuffer;
use crate::domain::model_names::types::FixedWords;
use crate::domain::node::types::SyntaxFile;
use ryo_language::Dictionary;
use ryo_language::NumericLiteralRow;
use ryo_language::Position;

/// The `numeric_literals` concept interface.
pub(crate) trait NumericLiteralsServicePort {
    /// What the number at `id` is, its value written into `value`: an integer's decimal digits, a float's binary64 text. None for a
    /// complex number and for any other node.
    fn number(
        &self,
        file: &SyntaxFile<'_>,
        id: Position,
        value: &mut TextBuffer,
    ) -> Option<NumberFacts>;

    /// Yield numeric constants in syntax order, formatting only as the caller advances.
    fn numeric_literal_rows<'a>(
        &'a self,
        syntax: &'a SyntaxFile<'_>,
        memo: &'a mut FixedWords,
        value: &'a mut TextBuffer,
        words: &'a mut Dictionary,
    ) -> impl Iterator<Item = NumericLiteralRow> + 'a;
}
