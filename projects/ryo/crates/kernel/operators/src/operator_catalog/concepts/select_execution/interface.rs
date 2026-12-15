//! Select the candidate source for one complete predicate.
use super::schema::{
    CandidateScan, ColumnWordsMatch, Fallibility, ScoredCandidate, SeedProjection, SourceMask,
};
use crate::compare::types::{AnswerBank, BoundComparison, LiteralWord, Scalar};
use crate::kernels::concepts::band::schema::PairPhase;
use crate::operands::types::ProbeMark;
use crate::operator_catalog::collections::operators::select::types::Candidates;
use crate::operator_catalog::collections::operators::select::types::{ProjectedColumn, Selection};
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::SelectArguments;
use crate::steps::types::SourceOrdinal;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::Count;
use ryo_table::table::types::{KeyReach, RowHit, RowNumber};
use ryo_table::table_read::interface::TableReadServicePort as TableRead;

/// Planning decision made once when binding a selection.
pub(crate) trait SelectExecutionServicePort {
    /// Select the candidate source for one complete predicate.
    fn plan_candidates(&self, condition: &Scalar, sources: Count) -> Candidates;
}

/// Open a cursor over the borrowed source tables.
pub(crate) trait CandidateInputs<S: TableRead> {
    /// Open a single-file cursor over sources that can reach every piece.
    #[cfg(test)]
    fn open_candidates(
        &self,
        candidates: &Candidates,
        probe: &ProbeMark,
    ) -> Result<CandidateScan<'_, S>, OperatorFault> {
        self.open_candidates_with_reach(
            candidates,
            probe,
            [KeyReach::EveryPiece; 2],
            PairPhase::SingleFile,
        )
    }

    /// Open a candidate scanner for the bound predicate, probe policy, and source key reach.
    fn open_candidates_with_reach(
        &self,
        candidates: &Candidates,
        probe: &ProbeMark,
        reaches: [KeyReach; 2],
        phase: PairPhase,
    ) -> Result<CandidateScan<'_, S>, OperatorFault>;
}

/// Advance the active scan without copying its current row.
pub(crate) trait CandidateCursor {
    /// Advance to the next candidate tuple, honoring probed early-break on `RowHit::Hit`.
    fn next_candidate(
        &mut self,
        previous_hit: RowHit,
    ) -> Result<Option<&[RowNumber]>, OperatorFault>;
}

/// Read the column mapping proved by a seeded join.
pub(crate) trait SeedColumns<'selection> {
    /// Read the driving root column of a seed projection.
    fn seed_key(&self) -> ColumnNumber;
    /// Read the optional residual destination column of a seed projection.
    fn seed_residual(&self) -> Option<ColumnNumber>;
    /// Read the projected column terms of a seed projection.
    fn seed_terms(&self) -> &'selection [Scalar];
}

/// Inspect and specialize a compiled selection for one worker.
pub(crate) trait SelectionRecipe {
    /// A seed lookup can supply this select directly when the only predicate is a join to
    /// the unpartitioned closure's origin and every requested output is a column.
    fn seed_projection(&self, arguments: &SelectArguments) -> Option<SeedProjection<'_>>;
    /// The prepared predicate used for native input and early-stop decisions.
    fn condition(&self) -> &Scalar;
    /// Matcher-free recipes can be shared as read-only data by the entire compatible graph.
    fn matcher(&self) -> Option<&BoundComparison>;
    /// Give only the retained worker step private 2-bit answer pages for its literal matchers.
    fn retain_answers(&mut self, bank: &mut AnswerBank);
    /// Fork the regex engines and retain the owner's exact resolved columns and literal IDs.
    fn fork(&self) -> Selection;
    /// A keyed select projects only source columns, so its requested output key
    /// can constrain its originating input without changing any predicate.
    fn mapped(&self, column: ColumnNumber) -> Option<ProjectedColumn>;
}

/// Resolve output columns from the authored select.
pub(crate) trait ProjectionShape {
    /// Bind the shape of a projection against ordered sources and aliases.
    fn projected(&self, inputs: &[&Shape]) -> Result<Shape, OperatorFault>;
}

/// Inspect a scalar predicate without evaluating rows.
pub(crate) trait PredicateTerms {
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
}

/// Combine required symbol constraints across conjunctions.
pub(crate) trait ConjunctConstraints {
    /// Intersect all positive symbol-literal constraints on `(source_ordinal, column)` across `conjuncts`.
    fn required_column_words(
        &self,
        source_ordinal: SourceOrdinal,
        column: ColumnNumber,
    ) -> Option<Vec<LiteralWord>>;
}
