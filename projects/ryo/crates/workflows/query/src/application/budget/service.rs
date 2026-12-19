//! Enforce the caller's fixed limit with a fresh memory reading before each rule.
use super::interface::BudgetServicePort;
use super::types::{
    BudgetGateFailure, BudgetGateMode, BudgetLimit, BudgetOutcome, BudgetPoint, BudgetProbe,
};
use crate::outbound::memory::errors::MemoryError;
use crate::outbound::memory::interface::MemoryOutboundPort;
use crate::outbound::memory::types::{MemoryBytes, SelectedMemory};
use instrumentation::{Instruments, OutcomeName, PointName};
use ryo_engine::rule_budget::interface::RuleBudgetServicePort;
use ryo_engine::rule_budget::types::BudgetCheck;
use ryo_language::author::types::ToolMessage;
use std::sync::Arc;

/// Check resident memory without re-resolving the run's configured limit.
#[derive(Debug)]
pub(super) struct BudgetService<M, I> {
    /// Probe supplied by the edge or deterministic fixed readings, shared across clones.
    memory: Arc<SelectedMemory<M>>,
    /// Maximum resident memory permitted for this run.
    limit: BudgetLimit,
    /// Recorder shared with the caller.
    kit: I,
}

impl<M, I: Clone> Clone for BudgetService<M, I> {
    fn clone(&self) -> Self {
        Self {
            memory: Arc::clone(&self.memory),
            limit: self.limit,
            kit: self.kit.clone(),
        }
    }
}

impl<M: MemoryOutboundPort, I: Instruments> BudgetService<M, I> {
    /// Bind the selected probe and captured limit once.
    pub(super) fn new(memory: SelectedMemory<M>, limit: BudgetLimit, kit: I) -> Self {
        Self {
            memory: Arc::new(memory),
            limit,
            kit,
        }
    }

    /// Reads the raw memory ceiling from the bound memory probe.
    fn probe_budget_bytes(&self) -> Result<MemoryBytes, MemoryError> {
        match self.memory.as_ref() {
            SelectedMemory::Port(port) => port.budget(),
            SelectedMemory::Fixed { budget, .. } => budget
                .clone()
                .map_err(|reason| MemoryError::Unreadable { reason }),
        }
    }

    /// Reads the current resident memory from the bound memory probe.
    fn probe_resident_bytes(&self) -> Result<MemoryBytes, MemoryError> {
        match self.memory.as_ref() {
            SelectedMemory::Port(port) => port.resident_bytes(),
            SelectedMemory::Fixed { resident, .. } => resident
                .clone()
                .map_err(|reason| MemoryError::Unreadable { reason }),
        }
    }

    /// Resolves the effective cap using `self.limit` without re-probing fixed caps.
    fn resolve_effective_limit(&self) -> Result<MemoryBytes, MemoryError> {
        match self.limit {
            BudgetLimit::Fixed(cap) => Ok(cap),
            BudgetLimit::Probed => self.probe_budget_bytes(),
        }
    }
}

impl<M: MemoryOutboundPort, I: Instruments> BudgetServicePort for BudgetService<M, I> {
    fn budget(&self) -> Result<BudgetCheck, MemoryError> {
        let point = PointName::from(BudgetPoint::Check);
        let start = self.kit.enter(point);
        let result = self.measure().map(|probe| probe.check);
        let outcome = match &result {
            Ok(BudgetCheck::Fits) => BudgetOutcome::Fits,
            Ok(BudgetCheck::Exceeds) => BudgetOutcome::Exceeds,
            Err(_) => BudgetOutcome::ReadError,
        };
        self.kit.outcome(point, OutcomeName::from(outcome));
        self.kit.leave(start, &[]);
        result
    }

    fn read_limit(&self) -> Result<MemoryBytes, MemoryError> {
        self.probe_budget_bytes()
    }

    fn check_within(&self, limit: MemoryBytes) -> Result<BudgetProbe, MemoryError> {
        let used = self.probe_resident_bytes()?;
        let check = if used <= limit {
            BudgetCheck::Fits
        } else {
            BudgetCheck::Exceeds
        };
        Ok(BudgetProbe { used, limit, check })
    }

    fn measure(&self) -> Result<BudgetProbe, MemoryError> {
        let limit = self.resolve_effective_limit()?;
        self.check_within(limit)
    }

    fn publish_gate(
        &self,
        mode: BudgetGateMode,
    ) -> impl FnOnce() -> Result<(), BudgetGateFailure> + Send + '_ {
        move || {
            let probe = match mode {
                BudgetGateMode::Within { limit, point } => {
                    let start = self.kit.enter(point);
                    let reading = self.check_within(limit);
                    self.kit.leave(start, &[]);
                    reading
                }
                BudgetGateMode::Effective => self.measure(),
            };
            match probe {
                Ok(reading) if reading.check == BudgetCheck::Exceeds => {
                    Err(BudgetGateFailure::Exceeded {
                        used: reading.used,
                        limit: reading.limit,
                    })
                }
                Ok(_) => Ok(()),
                Err(err) => Err(BudgetGateFailure::Unreadable(err)),
            }
        }
    }
}

impl<M: MemoryOutboundPort, I: Instruments> RuleBudgetServicePort for BudgetService<M, I> {
    fn check(&self) -> Result<BudgetCheck, ToolMessage> {
        // The cap applies to the whole process, independent of rule identity.
        self.budget()
            .map_err(|err| ToolMessage::from(err.to_string()))
    }
}
