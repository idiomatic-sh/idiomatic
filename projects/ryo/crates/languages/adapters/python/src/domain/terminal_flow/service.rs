//! One reverse-preorder fold for every function and compound statement.

use super::interface::TerminalFlow;
use crate::domain::terminal_flow::types::{Returns, TerminalOutcome};

/// The `terminal_flow` concept's implementation.
#[derive(Clone, Copy, Debug)]
pub(crate) struct TerminalFlowService<I> {
    /// Bound for the complete statement fold.
    instruments: I,
}

impl<I: ryo_language::Instruments> TerminalFlowService<I> {
    /// Use the worker that requested this function's outcome.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: ryo_language::Instruments> TerminalFlow for TerminalFlowService<I> {
    fn has_return(&self, value: TerminalOutcome) -> Returns {
        Returns(matches!(
            value,
            TerminalOutcome::Return
                | TerminalOutcome::RaiseOrReturn
                | TerminalOutcome::ConditionalReturn
        ))
    }

    fn and_then(&self, left: TerminalOutcome, right: TerminalOutcome) -> TerminalOutcome {
        use crate::domain::terminal_flow::types::TerminalOutcome::{
            ConditionalReturn, Implicit, None, Raise, RaiseOrReturn, Return,
        };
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
        use crate::domain::terminal_flow::types::TerminalOutcome::{
            ConditionalReturn, Implicit, None, Raise, RaiseOrReturn, Return,
        };
        self.instruments.measure_leaf(
            ryo_language::PointName::from(concat!(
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
