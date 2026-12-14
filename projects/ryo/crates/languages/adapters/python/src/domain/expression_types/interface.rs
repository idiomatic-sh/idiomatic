//! The `expression_types` concept's interface.

use crate::domain::expression_types::types::Resolution;
use crate::domain::nodes::types::Node;

use crate::domain::model_names::types::FixedWords;
use crate::domain::node::types::SyntaxFile;

/// The `expression_types` concept interface.
pub(crate) trait ExpressionTypes {
    /// Combine branch results while preserving known subtype relationships.
    fn union(&self, left: Resolution, right: Resolution) -> Resolution;

    /// Infer a result for the supported binary operations.
    fn binary(&self, op: Node, left: &Resolution, right: &Resolution) -> Resolution;
}

/// Stream the requested facts in syntax order.
pub(crate) trait ExpressionTypesServicePort {
    /// Writes the rows of the node `id`, whose basic type is `found`: one for each type it may be; none for a node that is no
    /// expression.
    fn type_rows(
        &self,
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        memo: &mut FixedWords,
        id: ryo_language::Position,
        found: &Resolution,
        rows: &mut impl ryo_language::Rows<ryo_language::ExpressionTypeRow>,
    );

    /// Resolve the key and emit its projection using one coordinate system.
    fn keyed_types(
        &self,
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
        key: ryo_language::CellWord,
        types: &[Resolution],
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        memo: &mut FixedWords,
        rows: &mut impl ryo_language::Rows<ryo_language::ExpressionTypeRow>,
    );

    /// Emit the complete result of one file request.
    fn expression_type_rows(
        &self,
        syntax: &SyntaxFile<'_, impl ryo_language::Instruments>,
        types: &[Resolution],
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        memo: &mut FixedWords,
        rows: &mut impl ryo_language::Rows<ryo_language::ExpressionTypeRow>,
    );
}
