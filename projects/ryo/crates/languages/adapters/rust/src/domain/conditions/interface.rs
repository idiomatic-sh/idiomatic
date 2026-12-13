//! Contract for the `conditions` domain concept.

use super::types::PlatformCondition;

/// Operations over Cargo dependency platform conditions.
pub(crate) trait Conditions {
    /// The batch operation bound to one worker.
    type Batch<I: ryo_language::Instruments, P: crate::domain::paths::interface::Paths>: Batch;

    /// Returns the empty platform condition used for unconditional dependencies.
    fn unconditional(&self) -> PlatformCondition;
}

/// Resolve the new platforms discovered in one project pass.
pub(crate) trait Batch {
    /// Path request store.
    type Paths;
    /// The provider's measurement kit.
    type Instruments;
    /// Bind platform discovery once per project worker.
    fn new(paths: Self::Paths, instruments: Self::Instruments) -> Self;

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
