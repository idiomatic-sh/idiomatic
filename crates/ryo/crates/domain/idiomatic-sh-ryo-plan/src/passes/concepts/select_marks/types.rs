//! Data types for scalar predicate pushdown marking over select steps.

use ryo_operators::{PlanExpression, StepNumber};

/// Planned scalar pushdown computed before mutating `Steps`.
pub(super) struct PushdownPatch {
    /// Join step to mark.
    pub step: StepNumber,
    /// Necessary condition pushed down from its sole consumer.
    pub condition: PlanExpression,
}

/// Whether an expression is total (cannot fail with a runtime call or dynamic error).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PushdownTotality {
    /// Total scalar expression.
    Total,
    /// Contains a function call or non-scalar literal that may fail or require dynamic dispatch.
    Fallible,
}
