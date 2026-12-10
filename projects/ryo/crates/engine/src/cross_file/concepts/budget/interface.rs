//! Per-rule budget check contract consulted before evaluating each cross-file rule.

use crate::cross_file::types::BudgetCheck;
use ryo_language::ToolMessage;
use ryo_operators::RuleOrdinal;

/// The per-rule budget asked before each cross-file rule so pressure refuses a rule rather than
/// aborting the whole call.
pub trait RuleBudget: Send + Sync {
    /// Answers whether `rule` fits the budget now; asked once per cross-file rule.
    ///
    /// # Errors
    ///
    /// Returns [`ToolMessage`] when reading the underlying budget measurement fails.
    fn check(&self, rule: RuleOrdinal) -> Result<BudgetCheck, ToolMessage>;
}
