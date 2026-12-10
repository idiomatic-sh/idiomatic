//! The `semantic_syntax` concept's interface.

use super::types::{TypeContext, TypingForm};
use crate::domain::nodes::types::Category;
use ryo_language::Position;

/// The `semantic_syntax` concept interface.
pub(crate) trait SemanticSyntax {
    /// The typing form a qualified name names: a generic constructor, one of the forms of `typing` that read some of their
    /// operands as types, or neither.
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
