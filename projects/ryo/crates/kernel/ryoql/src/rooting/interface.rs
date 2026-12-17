//! Assigns root source locations to parser nodes not already attributed to fragments.
use crate::check::types::BoundObservationInput;
use crate::checking::types::ImportIndex;
use crate::linking::errors::LinkingError;
use crate::program::types::FragmentProgram;
use crate::program::types::WrittenProgram;
use crate::query_tokens::types::QuerySourceId;
use crate::rooting::interface::RootingServicePort;
use std::collections::BTreeMap;

/// Assigns root source locations to parser nodes not already attributed to fragments.
pub trait RootingServicePort: Send + Sync {
    /// Assigns root source locations to parser nodes not already attributed to fragments.
    fn attribute_root(&self, program: &mut WrittenProgram, root: &QuerySourceId);

    /// Completes source-local identities for syntax ports that return named, unlinked programs.
    fn assign_root_identities(&self, program: &mut WrittenProgram);
    /// Bind declared external observation inputs in root steps without shadowing local steps.
    ///
    /// # Errors
    /// Reports the first invalid declaration or call with its source location.
    fn bind_declared_sources(
        &self,
        root: &mut WrittenProgram,
        observations: &[BoundObservationInput],
        imports: &ImportIndex,
        fragments: &BTreeMap<QuerySourceId, FragmentProgram>,
        source: &QuerySourceId,
    ) -> Result<(), LinkingError>;
}
