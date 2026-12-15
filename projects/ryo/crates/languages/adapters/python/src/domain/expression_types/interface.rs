//! The `expression_types` concept's interface.
use crate::domain::expression_types::types::Resolution;
use crate::domain::model_names::types::FixedWords;
use crate::domain::node::types::SyntaxFile;
use ryo_language::{CellWord, Dictionary, ExpressionTypeRow, Position, Rows};

/// Stream the requested facts in syntax order.
pub(crate) trait ExpressionTypesServicePort {
    /// Writes the rows of the node `id`, whose basic type is `found`: one for each type it may be; none for a node that is no
    /// expression.
    fn type_rows(
        &self,
        file: &SyntaxFile<'_>,
        words: &mut Dictionary,
        memo: &mut FixedWords,
        id: Position,
        found: &Resolution,
        rows: &mut impl Rows<ExpressionTypeRow>,
    );

    /// Resolve the key and emit its projection using one coordinate system.
    fn keyed_types(
        &self,
        file: &SyntaxFile<'_>,
        key: CellWord,
        types: &[Resolution],
        words: &mut Dictionary,
        memo: &mut FixedWords,
        rows: &mut impl Rows<ExpressionTypeRow>,
    );

    /// Emit the complete result of one file request.
    fn expression_type_rows(
        &self,
        syntax: &SyntaxFile<'_>,
        types: &[Resolution],
        words: &mut Dictionary,
        memo: &mut FixedWords,
        rows: &mut impl Rows<ExpressionTypeRow>,
    );
}
