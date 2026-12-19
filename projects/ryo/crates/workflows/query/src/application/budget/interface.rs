//! Evaluate process memory pressure while retaining typed probe errors.
use super::types::{BudgetCapturePolicy, BudgetGateFailure, BudgetGateMode, BudgetProbe};
use crate::outbound::memory::errors::MemoryError;
use crate::outbound::memory::types::MemoryBytes;
use ryo_engine::rule_budget::interface::RuleBudgetServicePort;
use ryo_engine::rule_budget::types::BudgetCheck;

/// Scoped RAII handle holding one captured memory ceiling active across an entire workflow run.
pub(crate) trait BudgetScopeServicePort {
    /// Captures the effective memory ceiling once for the active run and keeps it active until
    /// this scope handle is dropped.
    ///
    /// # Errors
    ///
    /// Returns the memory probe's failure if the ceiling cannot be read.
    fn capture(&mut self) -> Result<MemoryBytes, MemoryError>;
}

/// The query budget supplies the engine's per-rule check over a process-wide limit.
pub(crate) trait BudgetServicePort: RuleBudgetServicePort {
    /// Scoped RAII handle pinning the captured run ceiling for pre-run, cross-file, and publish checks.
    type Scope<'a>: From<(&'a Self, BudgetCapturePolicy)> + BudgetScopeServicePort + 'a
    where
        Self: 'a;

    /// Compare the current resident bytes to the captured limit.
    ///
    /// # Errors
    ///
    /// Returns the memory probe's failure before the engine translates it to a diagnostic.
    fn budget(&self) -> Result<BudgetCheck, MemoryError>;

    /// Probes current resident memory against an explicit `limit`.
    ///
    /// # Errors
    ///
    /// Returns the memory probe's failure if resident memory cannot be read.
    fn check_within(&self, limit: MemoryBytes) -> Result<BudgetProbe, MemoryError>;

    /// Resolves the effective cap (fixed or probed) and compares current resident memory against it.
    ///
    /// # Errors
    ///
    /// Returns the memory probe's failure if either the cap or resident memory cannot be read.
    fn measure(&self) -> Result<BudgetProbe, MemoryError>;

    /// Builds a narrow pre-publish gate closure carrying only this budget service and `mode`.
    fn publish_gate(
        &self,
        mode: BudgetGateMode,
    ) -> impl FnOnce() -> Result<(), BudgetGateFailure> + Send + '_;
}
