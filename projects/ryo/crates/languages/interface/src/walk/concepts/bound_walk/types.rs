//! Inputs to the provider's private walk constructor.

/// One worker's fresh roles and the provider's private constructor selection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WalkParts<R, C> {
    /// Services supplied by the registration edge.
    pub roles: R,
    /// Provider component constructors.
    pub constructors: C,
}
