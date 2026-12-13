//! Contract for the `conditions` domain concept.

use super::types::PlatformCondition;

/// Operations over Cargo dependency platform conditions.
pub(crate) trait Conditions {
    /// Returns the empty platform condition used for unconditional dependencies.
    fn unconditional(&self) -> PlatformCondition;

    /// Resolve the outstanding platform conditions, retaining earlier answers.
    fn resolve(
        &self,
        pending: &mut crate::domain::paths::types::Asked<
            crate::domain::rust_targets::types::Platform,
            PlatformCondition,
        >,
        show: impl FnMut(&crate::domain::rust_targets::types::Platform) -> PlatformCondition,
    );
}
