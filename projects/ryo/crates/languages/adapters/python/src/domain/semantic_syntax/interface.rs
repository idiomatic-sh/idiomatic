//! The `semantic_syntax` concept's interface.

use super::types::{TypeContext, TypingForm};
use crate::domain::model_names::types::FixedWords;
use crate::domain::node_projection::types::SyntaxFile;
use crate::domain::nodes::types::Category;
use ryo_language::Position;

/// The `semantic_syntax` concept interface.
pub(crate) trait SemanticSyntax: WriteSemanticSyntax {
    /// Classify a qualified name as a generic constructor, a typing form, or an ordinary value.
    #[must_use = "returns a value that should be used by the caller"]
    fn typing_form(&self, path: ryo_language::NameText<'_>) -> TypingForm;

    /// Whether a non-keyword `argument` among the call's `operands` is a type operand of `form`.
    /// Reads up to the second operand, or to the first expression for `TypeVar`; never the whole list.
    fn operand_place(
        &self,
        operands: impl Iterator<Item = Position>,
        argument: Position,
        form: TypingForm,
        category: impl FnMut(Position) -> Category,
    ) -> TypeContext;
}

/// Stream the requested facts in syntax order.
pub(crate) trait WriteSemanticSyntax {
    /// Emit the complete result of one file request.
    fn embedded_rows(
        &self,
        syntax: &SyntaxFile<'_, impl ryo_language::Instruments>,
        memo: &mut FixedWords,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::EmbeddedExpressionRow>,
    );
}
