//! The `semantic_syntax` concept's interface.
use super::types::Operand;
use super::types::{TypeContext, TypingForm};
use crate::domain::model_names::types::FixedWords;
use crate::domain::node::types::SyntaxFile;
use ryo_language::Dictionary;
use ryo_language::EmbeddedExpressionRow;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::RowsServicePort as Rows;

/// Stream the requested facts in syntax order.
pub(crate) trait SemanticSyntaxServicePort {
    /// The typing form a qualified name names: a generic constructor, one of the forms of `typing` that read some of their
    /// operands as types, or neither.
    #[must_use = "returns a value that should be used by the caller"]
    fn typing_form(&self, path: NameText<'_>) -> TypingForm;

    /// Whether a non-keyword `argument` among the call's `operands` is a type operand of `form`.
    /// Reads up to the second operand, or to the first expression for `TypeVar`; never the whole list.
    fn operand_place(
        &self,
        operands: impl Iterator<Item = Operand>,
        argument: Operand,
        form: TypingForm,
    ) -> TypeContext;

    /// Recorder shared across requests.
    type Recorder: Instruments;
    /// Retain the selected kit on the projection.
    fn instruments(&self) -> &Self::Recorder;
    /// Bind the chosen row destination for one projection.
    type Projection<'a, Out>: From<(&'a Self, &'a mut Out)>
        + SemanticSyntaxProjectionServicePort<Out>
    where
        Self: 'a,
        Out: 'a;
}
/// Write directly to the bound destination.
pub(crate) trait SemanticSyntaxProjectionServicePort<Out> {
    /// Emit the complete result of one file request.
    fn embedded_rows(
        &mut self,
        syntax: &SyntaxFile<'_>,
        memo: &mut FixedWords,
        words: &mut Dictionary,
    ) where
        Out: Rows<EmbeddedExpressionRow>;
}
