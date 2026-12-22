//! Execute a compiled pack under a single borrowed file.
use crate::pack_compile::schema::{AnchorProgram, BoundCandidate};
use ryo_language::NameText;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;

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
        file: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<Vec<BoundCandidate>, WalkError>;
}
