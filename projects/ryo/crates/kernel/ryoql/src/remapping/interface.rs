//! Rewrites step and relation sources in a select to their caller bindings.
use crate::expanding::types::StepIdentityMap;
use crate::fragment_binding::types::Bindings;
use crate::linking::errors::LinkingError;
use crate::query_syntax::types::Select;
use crate::query_tokens::types::QuerySourceId;
use crate::query_tokens::types::QueryTraceSite;
/// Rewrites step and relation sources in a select to their caller bindings.
pub trait RemappingServicePort: Send + Sync {
    /// Rewrites step and relation sources in a select to their caller bindings.
    ///
    /// # Errors
    /// Returns the located diagnostic for an invalid invocation.
    fn remap_select(
        &self,
        select: &mut Select,
        identities: &StepIdentityMap,
        inputs: &Bindings,
        parameters: &Bindings,
        source: &QuerySourceId,
        trace: &[QueryTraceSite],
    ) -> Result<(), LinkingError>;
}
