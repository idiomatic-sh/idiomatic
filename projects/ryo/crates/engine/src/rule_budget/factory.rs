//! Bind the caller's recorder to the unbounded budget.

use super::interface::RuleBudgetServicePort;
use super::service::RuleBudgetService;
use instrumentation::Instruments;

/// Record one decision for every rule the engine considers.
pub fn new(instruments: impl Instruments) -> impl RuleBudgetServicePort {
    RuleBudgetService::new(instruments)
}
