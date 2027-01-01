//! Helper enums for compiling inline predicates into [`AppliedPred`].

use super::super::ir_handle::types::AppliedPred;
use ryo::query::select::{PropRef, Property, ValueMod};

/// Closed affix/regex inline predicate kind.
#[derive(Clone, Copy)]
pub(crate) enum AffixKind {
    /// `starts_with`.
    Prefix,
    /// `ends_with`.
    Suffix,
    /// `matches`.
    Regex,
}

/// Outcome of compiling one inline predicate (zero, one, or multiple [`AppliedPred`]s).
pub(crate) enum CompiledPred {
    /// No predicate emitted (ignored stage or no-op).
    Empty,
    /// Single compiled predicate.
    One(AppliedPred),
    /// Multiple negated affix predicates.
    Many(Vec<AppliedPred>),
}

/// Outcome of attempting to bind an inline predicate as a direct `Selector::prop_is` join.
pub(crate) enum InlineJoinMatch {
    /// Predicate is a bare `PropRef` comparison (`Selector::prop_is`).
    Join {
        /// Property read on the current node.
        self_prop: Property,
        /// Target property reference with comparison modifier.
        other: ValueMod<PropRef>,
    },
    /// Predicate is not a bare `PropRef` join.
    NotJoin,
}
