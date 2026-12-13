//! Inspect bound scalar structure without evaluating it.
use crate::compare::types::Scalar;
use crate::operator_catalog::collections::operators::select::types::ProjectedColumn;
use crate::operator_catalog::concepts::select_execution::types::{
    ColumnWordsMatch, Fallibility, ScoredCandidate, SourceMask,
};
use crate::operator_catalog::concepts::tokens::types::SourceOrdinal;
use ryo_table::ColumnNumber;

/// Inspect bound scalar structure without evaluating it.
pub(crate) trait PredicateFacts {
    /// Flatten the top-level conjunction in authored order.
    fn flatten_conjuncts<'a>(&'a self, out: &mut Vec<&'a Scalar>);
    /// The source ordinals this expression reads, when representable.
    fn source_mask(&self) -> Option<SourceMask>;
    /// Whether evaluation can expose a deferred fault.
    fn fallibility(&self) -> Fallibility;
    /// The indexable literal constraint for this source, when present.
    fn single_source_candidate(&self, source: SourceOrdinal) -> Option<ScoredCandidate>;
    /// Whether this column has a finite positive symbol constraint.
    fn column_symbol_constraint(
        &self,
        source_ordinal: SourceOrdinal,
        column: ColumnNumber,
    ) -> ColumnWordsMatch;
    /// Identify a direct projection term.
    fn projected_column(&self) -> Option<ProjectedColumn>;
}
