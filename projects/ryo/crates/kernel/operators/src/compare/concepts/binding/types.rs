//! The normalized result of folding a bound predicate.
use crate::compare::types::Scalar;

/// A bound expression after combining same-column membership tests.
pub(super) struct FoldedPredicate(pub Scalar);
