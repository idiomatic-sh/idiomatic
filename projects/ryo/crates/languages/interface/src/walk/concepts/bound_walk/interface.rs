//! Bind provider-private factories to the caller's worker inputs.

use super::types::WalkParts;

/// A registration retains typed constructors so each reader owns a fresh worker.
pub trait BoundWalkServicePort<Roles, Constructors> {
    /// Produce fresh inputs for one language reader.
    fn parts(&self) -> WalkParts<Roles, Constructors>;
}
