//! Enforce the caller's fixed limit with a fresh memory reading before each rule.
use super::constants::PROBING_SLOT;
use super::interface::{BudgetScopeServicePort, BudgetServicePort};
use super::types::{
    BudgetCapturePolicy, BudgetGateFailure, BudgetGateMode, BudgetLimit, BudgetOutcome,
    BudgetPoint, BudgetProbe,
};
use crate::outbound::memory::errors::MemoryError;
use crate::outbound::memory::interface::MemoryOutboundPort;
use crate::outbound::memory::types::{MemoryBytes, SelectedMemory};
use instrumentation::{Instruments, OutcomeName, PointName};
use ryo_engine::rule_budget::interface::RuleBudgetServicePort;
use ryo_engine::rule_budget::types::BudgetCheck;
use ryo_language::author::types::ToolMessage;
use std::hint;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

/// Lock-free active-run captured ceiling shared across `BudgetService` clones so cross-file rule
/// checks reuse the run's single budget probe and reset cleanly when the scope drops.
#[derive(Debug, Default)]
struct CapturedLimitAtomics {
    /// `0` = uncaptured, `PROBING_SLOT` = probe in flight, `1..PROBING_SLOT` = active run scopes.
    slots: AtomicUsize,
    /// Captured resident-memory ceiling in bytes while `slots` is in `1..PROBING_SLOT`.
    limit_bytes: AtomicU64,
}

/// Whether a [`BudgetScopeReader`] currently holds a captured ceiling slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CapturedSlotState {
    /// No ceiling captured yet.
    Idle,
    /// Ceiling captured and must be released on drop.
    Captured,
}

/// Whether [`ProbeInFlightGuard`] still needs to clear `PROBING_SLOT` on drop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ProbeGuardState {
    /// Unwind must release `PROBING_SLOT` back to `0`.
    Armed,
    /// Probe finished normally and already published the final slot state.
    Disarmed,
}

/// Panic-safe guard resetting `slots` back to `0` if a custom memory probe unwinds mid-probe.
struct ProbeInFlightGuard<'a> {
    /// Shared slot counter transitioned to `PROBING_SLOT`.
    slots: &'a AtomicUsize,
    /// Whether dropping this guard must reset `slots` back to `0`.
    state: ProbeGuardState,
}

impl Drop for ProbeInFlightGuard<'_> {
    fn drop(&mut self) {
        if self.state == ProbeGuardState::Armed {
            self.slots.store(0_usize, Ordering::Release);
        }
    }
}

/// RAII handle keeping one captured memory ceiling active for the lifetime of a workflow run.
#[derive(Debug)]
pub(super) struct BudgetScopeReader<'a, M, I> {
    /// Owning budget service whose shared ceiling atomics this handle pins.
    service: &'a BudgetService<M, I>,
    /// Policy selecting how the ceiling is resolved when `capture()` runs.
    policy: BudgetCapturePolicy,
    /// Whether this handle currently holds one active slot in `service.captured`.
    state: CapturedSlotState,
}

impl<'a, M, I> From<(&'a BudgetService<M, I>, BudgetCapturePolicy)>
    for BudgetScopeReader<'a, M, I>
{
    fn from((service, policy): (&'a BudgetService<M, I>, BudgetCapturePolicy)) -> Self {
        Self {
            service,
            policy,
            state: CapturedSlotState::Idle,
        }
    }
}

impl<M: MemoryOutboundPort, I: Instruments> BudgetScopeServicePort for BudgetScopeReader<'_, M, I> {
    fn capture(&mut self) -> Result<MemoryBytes, MemoryError> {
        if self.state == CapturedSlotState::Captured {
            return Ok(MemoryBytes::from(
                self.service.captured.limit_bytes.load(Ordering::Acquire),
            ));
        }
        let limit = self.service.acquire_captured_limit(self.policy)?;
        self.state = CapturedSlotState::Captured;
        Ok(limit)
    }
}

impl<M, I> Drop for BudgetScopeReader<'_, M, I> {
    fn drop(&mut self) {
        if self.state == CapturedSlotState::Captured {
            let _prev = self
                .service
                .captured
                .slots
                .fetch_sub(1_usize, Ordering::AcqRel);
            self.state = CapturedSlotState::Idle;
        }
    }
}

/// Check resident memory without re-resolving the run's configured limit.
#[derive(Debug)]
pub(super) struct BudgetService<M, I> {
    /// Probe supplied by the edge or deterministic fixed readings, shared across clones.
    memory: Arc<SelectedMemory<M>>,
    /// Maximum resident memory permitted for this run.
    limit: BudgetLimit,
    /// Lock-free active-run captured ceiling shared across `QueryUseCaseImpl` and cross-file
    /// evaluation.
    captured: Arc<CapturedLimitAtomics>,
    /// Recorder shared with the caller.
    kit: I,
}

impl<M, I: Clone> Clone for BudgetService<M, I> {
    fn clone(&self) -> Self {
        Self {
            memory: Arc::clone(&self.memory),
            limit: self.limit,
            captured: Arc::clone(&self.captured),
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
            captured: Arc::new(CapturedLimitAtomics::default()),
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

    /// Acquires one active scope slot, probing the ceiling only when no run scope is active.
    fn acquire_captured_limit(
        &self,
        policy: BudgetCapturePolicy,
    ) -> Result<MemoryBytes, MemoryError> {
        loop {
            let current = self.captured.slots.load(Ordering::Acquire);
            if current == 0_usize {
                if self
                    .captured
                    .slots
                    .compare_exchange(0_usize, PROBING_SLOT, Ordering::AcqRel, Ordering::Acquire)
                    .is_err()
                {
                    continue;
                }
                let mut guard = ProbeInFlightGuard {
                    slots: &self.captured.slots,
                    state: ProbeGuardState::Armed,
                };
                let resolved = match policy {
                    BudgetCapturePolicy::ReadLimit => self.probe_budget_bytes(),
                    BudgetCapturePolicy::Effective => match self.limit {
                        BudgetLimit::Fixed(cap) => Ok(cap),
                        BudgetLimit::Probed => self.probe_budget_bytes(),
                    },
                };
                match resolved {
                    Ok(limit) => {
                        self.captured
                            .limit_bytes
                            .store(u64::from(limit), Ordering::Release);
                        self.captured.slots.store(1_usize, Ordering::Release);
                        guard.state = ProbeGuardState::Disarmed;
                        return Ok(limit);
                    }
                    Err(err) => {
                        self.captured.slots.store(0_usize, Ordering::Release);
                        guard.state = ProbeGuardState::Disarmed;
                        return Err(err);
                    }
                }
            }
            if current == PROBING_SLOT {
                hint::spin_loop();
                continue;
            }
            let next = current.saturating_add(1_usize);
            if next < PROBING_SLOT
                && self
                    .captured
                    .slots
                    .compare_exchange(current, next, Ordering::AcqRel, Ordering::Acquire)
                    .is_ok()
            {
                return Ok(MemoryBytes::from(
                    self.captured.limit_bytes.load(Ordering::Acquire),
                ));
            }
            hint::spin_loop();
        }
    }

    /// Resolves the effective cap using any active run capture or fixed cap before probing.
    fn resolve_effective_limit(&self) -> Result<MemoryBytes, MemoryError> {
        let slots = self.captured.slots.load(Ordering::Acquire);
        if slots > 0_usize && slots < PROBING_SLOT {
            return Ok(MemoryBytes::from(
                self.captured.limit_bytes.load(Ordering::Acquire),
            ));
        }
        match self.limit {
            BudgetLimit::Fixed(cap) => Ok(cap),
            BudgetLimit::Probed => self.probe_budget_bytes(),
        }
    }
}

impl<M: MemoryOutboundPort, I: Instruments> BudgetServicePort for BudgetService<M, I> {
    type Scope<'a>
        = BudgetScopeReader<'a, M, I>
    where
        Self: 'a;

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
                BudgetGateMode::WithinUnmeasured { limit } => self.check_within(limit),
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
