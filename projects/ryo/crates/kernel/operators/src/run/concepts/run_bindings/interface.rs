//! Immutable policy selections shared across recursive evaluations.

/// Immutable policy selections shared across recursive evaluations.
pub(crate) trait RunBindings {
    /// Kernel dispatcher chosen by the composition root.
    type Kernels;
    /// Early decision policy paired with those kernels.
    type Stops;
    /// Borrow the installed kernels.
    fn kernels(&self) -> &Self::Kernels;
    /// Borrow the installed stop policy.
    fn stops(&self) -> &Self::Stops;
}
