//! Inspect a scalar predicate without evaluating rows.
use crate::compare::types::{LiteralWord, Scalar};
use crate::operator_catalog::collections::operators::select::types::ProjectedColumn;
use crate::operator_catalog::concepts::select_execution::schema::{
    ColumnWordsMatch, Fallibility, ScoredCandidate, SourceMask,
};
use crate::steps::types::SourceOrdinal;
use ryo_table::table::schema::ColumnNumber;

/// Inspect a scalar predicate without evaluating rows.
pub(crate) trait PredicateTermsServicePort {
    /// Flatten all top-level `Scalar::And` conjuncts left-to-right.
    fn flatten_conjuncts<'a>(&'a self, out: &mut Vec<&'a Scalar>);
    /// Bitmask of source ordinals referenced by `expr` (`None` if any ordinal exceeds 63).
    fn source_mask(&self) -> Option<SourceMask>;
    /// Check whether `expr` contains a fallible pattern term whose lazy error order must be preserved.
    fn has_fallible(&self) -> Fallibility;
    /// Report whether `expr` is a positive symbol-literal constraint on `(source_ordinal, column)`
    /// already enforced by a `select_bucket` scan over that column.
    fn column_symbol_constraint(
        &self,
        source_ordinal: SourceOrdinal,
        column: ColumnNumber,
    ) -> ColumnWordsMatch;
    /// Extract a single-source indexable literal or membership candidate from one conjunct.
    fn single_source_candidate(&self, source_ordinal: SourceOrdinal) -> Option<ScoredCandidate>;
    /// Source and column ordinals of a direct projection term.
    fn projected_column(&self) -> Option<ProjectedColumn>;
    /// Intersect all positive symbol-literal constraints on `(source_ordinal, column)` across the predicate.
    fn required_column_words(
        &self,
        source_ordinal: SourceOrdinal,
        column: ColumnNumber,
    ) -> Option<Vec<LiteralWord>>;
}
