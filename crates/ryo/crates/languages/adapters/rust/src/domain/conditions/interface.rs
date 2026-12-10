//! Contract for the `conditions` domain concept.

use super::types::PlatformCondition;

/// Operations over Cargo dependency platform conditions.
pub(crate) trait Conditions {
    /// Returns the empty platform condition used for unconditional dependencies.
    fn unconditional(&self) -> PlatformCondition;
}
