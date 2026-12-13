//! Precision of a combined domain.

/// Precision of a combined domain.
pub(crate) trait CombinePrecision {
    /// Combines two precisions; the result is `Exact` only when both operands are `Exact`.
    #[must_use = "Propagate the combined DomainPrecision to guard exact certification."]
    fn combine(self, other: Self) -> Self;
}
