//! Predicates over one correlated capture tuple.
use crate::anchor_match::schema::{
    AnchorEmission, AnchorPreparation, AnchorProjection, AnchorSettlement, FileCoordinates,
    GuardTest,
};
use crate::pack_compile::schema::{AnchorHit, AnchorProgram};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{CommentDemand, FactRequest};

use crate::anchor_match::schema::{GuardFailure, GuardVerdict};
/// Evaluate predicates with only the columns they request.
pub trait GuardsServicePort {
    /// Resolve file-invariant predicates once per visit.
    /// # Errors
    /// Reject malformed pattern or dependency indices.
    fn prepare(
        &self,
        program: &AnchorProgram,
        file: &FileCoordinates<'_>,
        source: ByteSlice<'_>,
        storage: AnchorPreparation<'_>,
    ) -> Result<(), WalkError>;
    /// Finish deferred predicates that have all their enclosing evidence.
    /// # Errors
    /// Reject invalid waiting states and failed publication.
    fn resolve(&self, input: AnchorSettlement<'_>) -> Result<(), WalkError>;
    /// Evaluate local source predicates and capture matching ranges.
    /// # Errors
    /// Reject out-of-range captures.
    fn project(&self, input: AnchorProjection<'_>) -> Result<GuardVerdict, WalkError>;
    /// Order and test each row before retaining any of its captures.
    /// # Errors
    /// Reject an invalid subscriber or empty projection.
    fn emit(&self, batch: AnchorEmission<'_>) -> Result<(), WalkError>;
    /// Collect contextual reads for surviving rows.
    /// # Errors
    /// Reject an invalid subscriber or capture slot.
    fn requests(
        &self,
        program: &AnchorProgram,
        hits: &[AnchorHit],
        output: &mut Vec<FactRequest>,
    ) -> Result<CommentDemand, WalkError>;
    /// Test one predicate on a candidate.
    /// # Errors
    /// Report an undefined operand or an unsatisfied comparison.
    fn accepts(&self, test: GuardTest<'_>) -> Result<(), GuardFailure>;
}
