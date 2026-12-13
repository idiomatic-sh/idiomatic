//! Bound scan decisions and read-only facts used by projection and predicate consumers.
use super::types::{
    CandidateScan, ColumnWordsMatch, Fallibility, ScoredCandidate, SeedProjection, SourceMask,
};
use crate::compare::types::{LiteralWord, Scalar};
use crate::operator_catalog::collections::operators::select::types::{Candidates, ProjectedColumn};
use crate::{OperatorFault, ProbeMark, SelectArguments, SourceOrdinal};
use ryo_table::{ColumnNumber, Count, KeyReach, RowHit, RowNumber, Shape, TableRead};

/// Plan once per binding and open a scanner for the worker's current input tables.
pub(crate) trait SelectExecution {
    /// Select the candidate source for one complete predicate.
    fn plan_candidates(&self, condition: &Scalar, sources: Count) -> Candidates;
    /// Bind one input set and its reach metadata to that plan.
    fn open_candidates<'a, S>(
        &self,
        candidates: &Candidates,
        probe: &ProbeMark,
        inputs: &'a [S],
        reaches: [KeyReach; 2],
        phase: crate::kernels::concepts::band::schema::PairPhase,
    ) -> Result<CandidateScan<'a, S>, OperatorFault>
    where
        S: TableRead;
}

/// Advance a borrowed scan, respecting the previous hit for early termination.
pub(crate) trait CandidateRows {
    /// Yield the next row tuple or exhaustion.
    fn next_candidate(
        &mut self,
        previous_hit: RowHit,
    ) -> Result<Option<&[RowNumber]>, OperatorFault>;
}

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

/// Positive finite constraints shared across the predicates of an input.
pub(crate) trait SymbolConstraints {
    /// Intersect literal sets on a source column.
    fn required_column_words(
        &self,
        source_ordinal: SourceOrdinal,
        column: ColumnNumber,
    ) -> Option<Vec<LiteralWord>>;
}

/// Resolve the output schema from ordered source shapes.
pub(crate) trait ProjectionShape {
    /// Check aliases, references and column types.
    fn projected(&self, inputs: &[&Shape]) -> Result<Shape, OperatorFault>;
}

/// Recognize closure seed and destination equalities in a bound selection.
pub(crate) trait SeedBinding {
    /// Borrow the direct projection when the seed can drive the traversal.
    fn seed_projection(&self, arguments: &SelectArguments) -> Option<SeedProjection<'_>>;
}

/// Access the execution policy chosen for this worker.
pub(crate) trait SelectWorker {
    /// Reader used for both planning and opening candidate scans.
    fn select_execution(&self) -> &impl SelectExecution;
}
