//! Default unbounded rule budget adapter always answering `BudgetCheck::Fits`.

use super::interface::RuleBudgetServicePort;
use super::types::BudgetCheck;
use crate::cross_file::types::{CrossFileOutcome, CrossFilePoint};
use instrumentation::Instruments;
use ryo_language::author::types::ToolMessage;
use ryo_operators::prepare::types::RuleOrdinal;

/// Rule budget that always permits every cross-file rule to run while recording the budget point.
#[derive(Clone, Debug)]
pub(super) struct RuleBudgetService<I> {
    /// Measuring adapter recording `cross_file.budget.check` and `fits`.
    instruments: I,
}

impl<I> RuleBudgetService<I>
where
    I: Instruments,
{
    /// Builds the budget that always answers `Ok(BudgetCheck::Fits)`.
    #[must_use = "Supply this budget when no memory cap is configured."]
    pub(super) const fn new(kit: I) -> Self {
        Self { instruments: kit }
    }
}

impl<I> RuleBudgetServicePort for RuleBudgetService<I>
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
