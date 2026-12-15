//! Select cross-file execution without a resident-memory limit.

use crate::cross_file::interface::RuleBudgetServicePort;
use instrumentation::Instruments;

/// Build the unbounded rule budget with the caller's recorder. Supply this
/// budget to [`crate::CrossFileParts`] when every rule may proceed.
#[must_use = "pass the budget to the cross-file engine"]
pub fn new(instruments: impl Instruments) -> impl RuleBudgetServicePort {
    crate::rule_budget::factory::new(instruments)
}
