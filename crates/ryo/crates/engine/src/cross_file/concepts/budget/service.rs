//! Default unbounded rule budget adapter always answering `BudgetCheck::Fits`.

use super::interface::RuleBudget;
use crate::cross_file::constants::{CROSS_FILE_BUDGET_CHECK, OUTCOME_FITS};
use crate::cross_file::types::BudgetCheck;
use instrumentation::Instruments;
use ryo_language::ToolMessage;
use ryo_operators::RuleOrdinal;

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
        let start = self.instruments.enter(CROSS_FILE_BUDGET_CHECK);
        self.instruments
            .outcome(CROSS_FILE_BUDGET_CHECK, OUTCOME_FITS);
        self.instruments.leave(start, &[]);
        Ok(BudgetCheck::Fits)
    }
}
