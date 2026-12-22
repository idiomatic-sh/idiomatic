//! Execute a compiled pack under a single borrowed file.
use crate::pack_compile::schema::{AnchorProgram, BoundCandidate};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_plan::pattern_plan::types::PolicyRequest;

/// Native file execution with on-demand publication.
pub trait SharedFlowServicePort {
    /// Policy bound once by the caller.
    type Policy: PolicyServicePort;
    /// Run one traversal, publishing only accepted, unsuppressed projections.
    ///
    /// # Errors
    ///
    /// Propagates parser failures before any policy can run.
    fn execute(
        &self,
        program: &AnchorProgram,
        source: ByteSlice<'_>,
    ) -> Result<Vec<BoundCandidate>, WalkError>;
}

/// Candidate decision.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Disposition {
    /// Publish this candidate.
    Publish,
    /// The selected policy suppresses this candidate.
    Suppress,
}

/// Deferred, file-local policy evaluation.
pub trait PolicyServicePort {
    /// Shared state computed once for a live file.
    type Facts;
    /// Initialize this file's policy state, even when the result is empty.
    fn prepare(&self, source: ByteSlice<'_>) -> Self::Facts;
    /// Evaluate one pack request against a bound candidate.
    fn decide(
        &self,
        facts: &Self::Facts,
        request: &PolicyRequest,
        candidate: BoundCandidate,
    ) -> Disposition;
}
