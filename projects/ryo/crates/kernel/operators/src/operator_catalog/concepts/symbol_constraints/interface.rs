//! Positive finite constraints shared across the predicates of an input.
use crate::compare::types::LiteralWord;
use crate::operator_catalog::concepts::tokens::types::SourceOrdinal;
use ryo_table::ColumnNumber;

/// Positive finite constraints shared across the predicates of an input.
pub(crate) trait SymbolConstraints {
    /// Intersect literal sets on a source column.
    fn required_column_words(
        &self,
        source_ordinal: SourceOrdinal,
        column: ColumnNumber,
    ) -> Option<Vec<LiteralWord>>;
}
