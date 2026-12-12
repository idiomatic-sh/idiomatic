//! Contract for the `conditions` domain concept.

use super::types::PlatformCondition;

/// Operations over Cargo dependency platform conditions.
pub(crate) trait Conditions {
    /// The batch operation bound to one worker.
    type Batch<'i, I: ryo_language::Instruments + 'i>: Batch;
    /// Bind the project operation to the requesting worker.
    fn batch<'i, I>(&self, instruments: &'i I) -> Self::Batch<'i, I>
    where
        I: ryo_language::Instruments;

    /// Returns the empty platform condition used for unconditional dependencies.
    fn unconditional(&self) -> PlatformCondition;
}

/// Resolve the new platforms discovered in one project pass.
pub(crate) trait Batch {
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
