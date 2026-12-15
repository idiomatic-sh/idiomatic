//! Bind the caller's recorder to the unbounded budget.

use super::service::RuleBudgetService;
use crate::cross_file::interface::RuleBudgetServicePort;
use instrumentation::Instruments;

/// Record one decision for every rule the engine considers.
pub(crate) fn new(instruments: impl Instruments) -> impl RuleBudgetServicePort {
    RuleBudgetService::new(instruments)
}
