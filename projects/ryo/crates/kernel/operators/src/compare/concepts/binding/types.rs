//! Bound operands before the binder chooses their scalar representation.
use crate::compare::types::{Membership, Scalar};

/// A bound expression after combining same-column membership tests.
pub(super) struct FoldedPredicate(pub Scalar);

/// A bound list may contain row expressions as well as literal values.
pub(in crate::compare) struct MembershipList {
    /// Value tested against this list.
    pub subject: Scalar,
    /// Ordered list of alternatives.
    pub items: Vec<Scalar>,
    /// Inclusion or exclusion requested by the author.
    pub membership: Membership,
}

/// An ordered sequence of predicates combined by one connective.
pub(in crate::compare) struct PredicateChain {
    /// Boolean connective shared across these leaves.
    pub chain: FoldChain,
    /// Left-to-right evaluation order.
    pub leaves: Vec<Scalar>,
}

/// Only the two chains whose comparison and null semantics permit folding.
#[derive(Clone, Copy)]
pub(in crate::compare) enum FoldChain {
    /// Any equality suffices.
    Disjunction,
    /// Every inequality must hold and the subject must be present.
    Conjunction,
}
