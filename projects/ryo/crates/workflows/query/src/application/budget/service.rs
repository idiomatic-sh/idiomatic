//! Concrete [`ryo_engine::RuleBudget`] backed by an injected [`MemoryOutboundPort`] and measurement kit.

use super::types::{BudgetOutcome, BudgetPoint};
use crate::outbound::memory::interface::MemoryOutboundPort;
use crate::outbound::memory::types::MemoryBytes;
use instrumentation::{Instruments, OutcomeName, PointName};
use ryo_engine::{BudgetCheck, RuleBudget};
use ryo_language::ToolMessage;
use ryo_operators::RuleOrdinal;

/// Enforces a captured resident-memory cap during cross-file rule evaluation.
#[derive(Debug)]
pub struct ResidentBudget<M, I> {
    /// Injected memory probe.
    memory: M,
    /// Maximum resident memory permitted for the run.
    budget: MemoryBytes,
    /// Injected measurement kit.
    instruments: I,
}

impl<M, I> ResidentBudget<M, I> {
    /// Creates a resident-memory budget guard over `memory`, `budget`, and `instruments`.
    #[must_use = "pass the constructed ResidentBudget into a cross-file engine composition"]
    pub const fn new(memory: M, budget: MemoryBytes, instruments: I) -> Self {
        Self {
            memory,
            budget,
            instruments,
        }
    }
}

impl<M: MemoryOutboundPort, I: Instruments> RuleBudget for ResidentBudget<M, I> {
    fn check(&self, _rule: RuleOrdinal) -> Result<BudgetCheck, ToolMessage> {
        let point = PointName::from(BudgetPoint::Check);
        let start = self.instruments.enter(point);
        match self.memory.resident_bytes() {
            Ok(used) if used <= self.budget => {
                self.instruments
                    .outcome(point, OutcomeName::from(BudgetOutcome::Fits));
                self.instruments.leave(start, &[]);
                Ok(BudgetCheck::Fits)
            }
            Ok(_used) => {
                self.instruments
                    .outcome(point, OutcomeName::from(BudgetOutcome::Exceeds));
                self.instruments.leave(start, &[]);
                Ok(BudgetCheck::Exceeds)
            }
            Err(err) => {
                self.instruments
                    .outcome(point, OutcomeName::from(BudgetOutcome::ReadError));
                self.instruments.leave(start, &[]);
                Err(ToolMessage::from(err.to_string()))
            }
        }
    }
}
