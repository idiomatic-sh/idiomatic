//! Inputs and decisions for checking pre-witness row guards.

use crate::screen::concepts::compile::types::BindingWitnessPlan;
use crate::screen::types::{ParseRecovery, Verdict};

/// Outcome of pre-witness row-guard checks for a single binding.
pub(crate) enum GuardDecision<'a> {
    /// Binding already has a final verdict (`Skip`, `Run`, or `DeferredEmpty`).
    Resolved(Verdict),
    /// Binding proceeds to witness evaluation against `plan`.
    Evaluate(&'a BindingWitnessPlan),
}

/// Pre-fetched file guard snapshot hoisted once per checks pass.
pub(crate) struct GuardContext<'a> {
    /// Relations currently recorded as partial in this file.
    pub(crate) partials: &'a [ryo_relations::Relation],
    /// Parse recovery state of this file.
    pub(crate) parse: ParseRecovery,
}
