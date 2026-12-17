//! One reverse-preorder fold for every function and compound statement.
use super::interface::TerminalFlowServicePort;
use crate::domain::terminal_flow::types::TerminalOutcome::{
    ConditionalReturn, Implicit, None, Raise, RaiseOrReturn, Return,
};
use crate::domain::terminal_flow::types::{Returns, TerminalOutcome};
use ryo_language::Instruments;
use ryo_language::PointName;

/// The `terminal_flow` concept's implementation.
#[derive(Clone, Copy, Debug)]
pub(super) struct TerminalFlowService<I> {
    /// Bound for the complete statement fold.
    instruments: I,
}
impl<I: Instruments> TerminalFlowService<I> {
    /// Use the worker that requested this function's outcome.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
impl<I: Instruments> TerminalFlowServicePort for TerminalFlowService<I> {
    fn has_return(&self, value: TerminalOutcome) -> Returns {
        Returns(matches!(value, Return | RaiseOrReturn | ConditionalReturn))
    }

    fn and_then(&self, left: TerminalOutcome, right: TerminalOutcome) -> TerminalOutcome {
        match (left, right) {
            (None | Implicit, other) | (other, None | Implicit) => other,
            (ConditionalReturn, ConditionalReturn) => ConditionalReturn,
            (Raise, ConditionalReturn | Return)
            | (ConditionalReturn | Return, Raise)
            | (RaiseOrReturn, _)
            | (_, RaiseOrReturn) => RaiseOrReturn,
            (Return, ConditionalReturn | Return) | (ConditionalReturn, Return) => Return,
            (Raise, Raise) => Raise,
        }
    }

    fn branch(&self, left: TerminalOutcome, right: TerminalOutcome) -> TerminalOutcome {
        self.instruments.measure_leaf(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(TerminalFlowService.branch)
            )),
            || match (left, right) {
                (None, other) | (other, None) => other,
                (Implicit, Implicit | Raise) | (Raise, Implicit) => Implicit,
                (Implicit, Return | RaiseOrReturn | ConditionalReturn)
                | (Return | RaiseOrReturn | ConditionalReturn, Implicit)
                | (ConditionalReturn, ConditionalReturn) => ConditionalReturn,
                (Raise, ConditionalReturn | Return)
                | (ConditionalReturn | Return, Raise)
                | (RaiseOrReturn, _)
                | (_, RaiseOrReturn) => RaiseOrReturn,
                (Return, ConditionalReturn | Return) | (ConditionalReturn, Return) => Return,
                (Raise, Raise) => Raise,
            },
        )
    }
}
