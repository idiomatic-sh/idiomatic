//! Evaluate process memory pressure while retaining typed probe errors.

use crate::outbound::memory::errors::MemoryError;
use ryo_engine::{BudgetCheck, RuleBudget};

/// The query budget supplies the engine's per-rule check over a process-wide limit.
pub(crate) trait BudgetServicePort: RuleBudget {
    /// Compare the current resident bytes to the captured limit.
    ///
    /// # Errors
    ///
    /// Returns the memory probe's failure before the engine translates it to a diagnostic.
    fn budget(&self) -> Result<BudgetCheck, MemoryError>;
}
