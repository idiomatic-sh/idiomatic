//! Decision before evaluating a cross-file rule.

/// Budget verdict returned by `RuleBudgetServicePort::check` for one cross-file rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum BudgetCheck {
    /// The rule runs.
    Fits,
    /// The rule answers `RuleAnswer::Refused(FileRefusal::OverBudget)`.
    Exceeds,
}
