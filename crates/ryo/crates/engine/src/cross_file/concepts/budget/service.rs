//! Default unbounded rule budget adapter always answering `BudgetCheck::Fits`.

use super::interface::RuleBudget;
use crate::cross_file::constants::{
    WIRE_OUTCOME_EXCEEDS, WIRE_OUTCOME_FITS, WIRE_OUTCOME_READ_ERROR,
};
use crate::cross_file::types::{BudgetCheck, CrossFileOutcome, CrossFilePoint};
use instrumentation::{Instruments, OutcomeName, outcome_literal};
use ryo_language::ToolMessage;
use ryo_operators::RuleOrdinal;

/// Const wire-name mapping backing the public `OUTCOME_*` constants in `cross_file::constants`.
pub(crate) const fn budget_outcome_name(outcome: CrossFileOutcome) -> OutcomeName {
    match outcome {
        CrossFileOutcome::Fits => const { outcome_literal(WIRE_OUTCOME_FITS) },
        CrossFileOutcome::Exceeds => const { outcome_literal(WIRE_OUTCOME_EXCEEDS) },
        CrossFileOutcome::ReadError => const { outcome_literal(WIRE_OUTCOME_READ_ERROR) },
    }
}

/// Rule budget that always permits every cross-file rule to run while recording the budget point.
#[derive(Clone, Debug)]
pub struct UnboundedBudget<I> {
    /// Measuring adapter recording `cross_file.budget.check` and `fits`.
    instruments: I,
}

impl<I> UnboundedBudget<I>
where
    I: Instruments,
{
    /// Builds the budget that always answers `Ok(BudgetCheck::Fits)`.
    #[must_use = "Pass UnboundedBudget into CrossFileService::new when no memory cap is configured."]
    pub const fn new(kit: I) -> Self {
        Self { instruments: kit }
    }
}

impl<I> RuleBudget for UnboundedBudget<I>
where
    I: Instruments,
{
    fn check(&self, _rule: RuleOrdinal) -> Result<BudgetCheck, ToolMessage> {
        let start = self.instruments.enter(CrossFilePoint::BudgetCheck.into());
        self.instruments.outcome(
            CrossFilePoint::BudgetCheck.into(),
            CrossFileOutcome::Fits.into(),
        );
        self.instruments.leave(start, &[]);
        Ok(BudgetCheck::Fits)
    }
}
