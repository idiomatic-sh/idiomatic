//! Rewrites step and relation sources in a select to their caller bindings.
use crate::binding::types::Bindings;
use crate::linking::errors::LinkingError;
use crate::query_syntax::types::Select;
use crate::query_tokens::types::QuerySourceId;
use crate::query_tokens::types::QueryTraceSite;
use crate::query_tokens::types::StepIdentity;
use std::collections::BTreeMap;
///
/// # Errors
/// Returns the located diagnostic for an invalid invocation.

/// Rewrites step and relation sources in a select to their caller bindings.
pub trait RemappingServicePort: Send + Sync {
    /// Rewrites step and relation sources in a select to their caller bindings.
    ///
    /// # Errors
    /// Returns the located diagnostic for an invalid invocation.
    fn remap_select(
        &self,
        select: &mut Select,
        identities: &BTreeMap<StepIdentity, StepIdentity>,
        inputs: &Bindings,
        parameters: &Bindings,
        source: &QuerySourceId,
        trace: &[QueryTraceSite],
    ) -> Result<(), LinkingError>;
}
