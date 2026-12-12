//! Worker state for TypeScript operator placement.

/// Scans children of a unary or binary expression for its operator.
#[derive(Debug)]
pub(crate) struct OperatorFinder<'i, I> {
    /// The numbered writer's instrument kit.
    pub(crate) instruments: &'i I,
}
