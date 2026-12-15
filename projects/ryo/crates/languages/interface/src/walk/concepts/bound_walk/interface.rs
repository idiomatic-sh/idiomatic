//! Bind provider-private factories to the caller's worker inputs.

use super::types::WalkParts;

/// A registration retains typed constructors so each reader owns a fresh worker.
pub trait BoundWalkServicePort {
    /// Caller-selected roles.
    type Roles;
    /// Provider-private constructors.
    type Constructors;
    /// Produce fresh inputs for one language reader.
    fn parts(&self) -> WalkParts<Self::Roles, Self::Constructors>;
}
