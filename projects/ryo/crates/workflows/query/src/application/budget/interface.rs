//! Evaluate process memory pressure while retaining typed probe errors.
use crate::outbound::memory::errors::MemoryError;
use ryo_engine::rule_budget::interface::RuleBudgetServicePort;
use ryo_engine::rule_budget::types::BudgetCheck;

/// The query budget supplies the engine's per-rule check over a process-wide limit.
pub(crate) trait BudgetServicePort: RuleBudgetServicePort {
    /// Compare the current resident bytes to the captured limit.
    ///
    /// # Errors
    ///
    /// Returns the memory probe's failure before the engine translates it to a diagnostic.
    fn budget(&self) -> Result<BudgetCheck, MemoryError>;
}
