//! The `expression_types` concept's interface.
use crate::domain::expression_types::types::Resolution;
use crate::domain::model_names::types::FixedWords;
use crate::domain::node::types::SyntaxFile;
use ryo_language::CellWord;
use ryo_language::Dictionary;
use ryo_language::ExpressionTypeRow;
use ryo_language::Instruments;
use ryo_language::Position;
use ryo_language::RowsServicePort as Rows;

/// Stream the requested facts in syntax order.
pub(crate) trait ExpressionTypesServicePort {
    /// Recorder shared across requests.
    type Recorder: Instruments;
    /// Retain the selected kit on the projection.
    fn instruments(&self) -> &Self::Recorder;
    /// Bind the chosen row destination for one projection.
    type Projection<'a, Out>: From<(&'a Self, &'a mut Out)>
        + ExpressionTypesProjectionServicePort<Out>
    where
        Self: 'a,
        Out: 'a;
}
/// Write directly to the bound destination.
pub(crate) trait ExpressionTypesProjectionServicePort<Out> {
    /// Writes the rows of the node `id`, whose basic type is `found`: one for each type it may be; none for a node that is no
    /// expression.
    fn type_rows(
        &mut self,
        file: &SyntaxFile<'_>,
        words: &mut Dictionary,
        memo: &mut FixedWords,
        id: Position,
        found: &Resolution,
    ) where
        Out: Rows<ExpressionTypeRow>;

    /// Resolve the key and emit its projection using one coordinate system.
    fn keyed_types(
        &mut self,
        file: &SyntaxFile<'_>,
        key: CellWord,
        types: &[Resolution],
        words: &mut Dictionary,
        memo: &mut FixedWords,
    ) where
        Out: Rows<ExpressionTypeRow>;

    /// Emit the complete result of one file request.
    fn expression_type_rows(
        &mut self,
        syntax: &SyntaxFile<'_>,
        types: &[Resolution],
        words: &mut Dictionary,
        memo: &mut FixedWords,
    ) where
        Out: Rows<ExpressionTypeRow>;
}
