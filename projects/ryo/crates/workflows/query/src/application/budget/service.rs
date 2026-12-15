//! Enforce the caller's fixed limit with a fresh memory reading before each rule.
use super::interface::BudgetServicePort;
use super::types::{BudgetOutcome, BudgetPoint};
use crate::outbound::memory::errors::MemoryError;
use crate::outbound::memory::interface::MemoryOutboundPort;
use crate::outbound::memory::types::MemoryBytes;
use instrumentation::{Instruments, OutcomeName, PointName};
use ryo_engine::BudgetCheck;
use ryo_engine::cross_file::interface::RuleBudgetServicePort;
use ryo_language::ToolMessage;
use ryo_operators::RuleOrdinal;

/// Check resident memory without re-resolving the run's configured limit.
#[derive(Debug)]
pub(super) struct BudgetService<M, I> {
    /// Probe supplied by the edge.
    memory: M,
    /// Maximum resident memory permitted for this run.
    limit: MemoryBytes,
    /// Recorder shared with the caller.
    kit: I,
}

impl<M, I> BudgetService<M, I> {
    /// Bind the selected probe and captured limit once.
    pub(super) const fn new(memory: M, limit: MemoryBytes, kit: I) -> Self {
        Self { memory, limit, kit }
    }
}

impl<M: MemoryOutboundPort, I: Instruments> BudgetServicePort for BudgetService<M, I> {
    fn budget(&self) -> Result<BudgetCheck, MemoryError> {
        let point = PointName::from(BudgetPoint::Check);
        let start = self.kit.enter(point);
        let result = self.memory.resident_bytes().map(|used| {
            if used <= self.limit {
                BudgetCheck::Fits
            } else {
                BudgetCheck::Exceeds
            }
        });
        let outcome = match &result {
            Ok(BudgetCheck::Fits) => BudgetOutcome::Fits,
            Ok(BudgetCheck::Exceeds) => BudgetOutcome::Exceeds,
            Err(_) => BudgetOutcome::ReadError,
        };
        self.kit.outcome(point, OutcomeName::from(outcome));
        self.kit.leave(start, &[]);
        result
    }
}

impl<M: MemoryOutboundPort, I: Instruments> RuleBudgetServicePort for BudgetService<M, I> {
    fn check(&self, _rule: RuleOrdinal) -> Result<BudgetCheck, ToolMessage> {
        // The cap applies to the whole process, independent of rule identity.
        self.budget()
            .map_err(|err| ToolMessage::from(err.to_string()))
    }
}
