//! Resource limits selected for individual cross-file rules.
use super::types::BudgetCheck;
use ryo_language::author::types::ToolMessage;
use ryo_operators::prepare::types::RuleOrdinal;

/// The per-rule budget asked before each cross-file rule so pressure refuses a rule rather than
/// aborting the whole call.
pub trait RuleBudgetServicePort: Send + Sync {
    /// Answers whether `rule` fits the budget now; asked once per cross-file rule.
    ///
    /// # Errors
    ///
    /// Returns [`ToolMessage`] when reading the underlying budget measurement fails.
    fn check(&self, rule: RuleOrdinal) -> Result<BudgetCheck, ToolMessage>;
}
