//! Behavioral proofs for [`super::interface::BudgetServicePort`].
use super::interface::BudgetServicePort;
use crate::outbound::memory::errors::MemoryError;
use crate::outbound::memory::fixtures::fake::MemoryFake;
use crate::outbound::memory::interface::MemoryOutboundPort;
use crate::outbound::memory::types::{MemoryBytes, MemoryFailure, SelectedMemory};
use instrumentation::recording::Recorder;
use ryo_engine::rule_budget::interface::RuleBudgetServicePort as _;
use ryo_engine::rule_budget::types::BudgetCheck;
use ryo_language::author::types::ToolMessage;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

#[test]
fn reports_fits_when_resident_bytes_are_within_budget() {
    let fake = MemoryFake::with_bytes(MemoryBytes::from(1000_u64), MemoryBytes::from(500_u64));
    let recorder = Recorder::default();
    let guard = super::factory::new(
        SelectedMemory::Port(fake),
        MemoryBytes::from(1000_u64),
        recorder.clone(),
    );

    assert_eq!(
        guard.check(),
        Ok(BudgetCheck::Fits),
        "resident bytes under budget must fit"
    );
    assert_budget_outcome(&recorder, "fits");
}

#[test]
fn reports_exceeds_when_resident_bytes_exceed_budget() {
    let fake = MemoryFake::with_bytes(MemoryBytes::from(1000_u64), MemoryBytes::from(1500_u64));
    let recorder = Recorder::default();
    let guard = super::factory::new(
        SelectedMemory::Port(fake),
        MemoryBytes::from(1000_u64),
        recorder.clone(),
    );

    assert_eq!(
        guard.check(),
        Ok(BudgetCheck::Exceeds),
        "resident bytes above budget must exceed"
    );
    assert_budget_outcome(&recorder, "exceeds");
}

#[test]
fn preserves_the_typed_read_error_before_engine_translation() {
    let error = MemoryError::Unreadable {
        reason: MemoryFailure::from("resident counter missing".to_owned()),
    };
    let probe = MemoryFake::scripted(Ok(MemoryBytes::from(123_u64)), Err(error.clone()));
    let recorder = Recorder::default();
    let guard = super::factory::new(
        SelectedMemory::Port(probe),
        MemoryBytes::from(123_u64),
        recorder.clone(),
    );

    assert_eq!(guard.budget(), Err(error));
    assert_budget_outcome(&recorder, "read_error");
}

#[test]
fn propagates_memory_read_failure_as_tool_message() {
    let fake = MemoryFake::scripted(
        Err(MemoryError::Unreadable {
            reason: MemoryFailure::from("proc unavailable".to_owned()),
        }),
        Err(MemoryError::Unreadable {
            reason: MemoryFailure::from("proc unavailable".to_owned()),
        }),
    );
    let recorder = Recorder::default();
    let guard = super::factory::new(
        SelectedMemory::Port(fake),
        MemoryBytes::from(1000_u64),
        recorder.clone(),
    );

    assert_eq!(
        guard.check(),
        Err(ToolMessage::from(
            "cannot read the machine's memory: proc unavailable".to_owned()
        ))
    );
    assert_budget_outcome(&recorder, "read_error");
}

#[test]
fn enforces_exact_zero_and_u64_max_budget_boundaries_fail_closed() {
    // Exact equality fits; +1 byte exceeds.
    let at_cap = super::factory::new(
        SelectedMemory::Port(MemoryFake::with_bytes(
            MemoryBytes::from(1024_u64),
            MemoryBytes::from(1024_u64),
        )),
        MemoryBytes::from(1024_u64),
        Recorder::default(),
    );
    assert_eq!(at_cap.check(), Ok(BudgetCheck::Fits));

    let over_by_one = super::factory::new(
        SelectedMemory::Port(MemoryFake::with_bytes(
            MemoryBytes::from(1024_u64),
            MemoryBytes::from(1025_u64),
        )),
        MemoryBytes::from(1024_u64),
        Recorder::default(),
    );
    assert_eq!(over_by_one.check(), Ok(BudgetCheck::Exceeds));

    // Zero budget fits only at 0 resident bytes and refuses any non-zero usage including u64::MAX.
    let zero_at_zero = super::factory::new(
        SelectedMemory::Port(MemoryFake::with_bytes(
            MemoryBytes::from(0_u64),
            MemoryBytes::from(0_u64),
        )),
        MemoryBytes::from(0_u64),
        Recorder::default(),
    );
    assert_eq!(zero_at_zero.check(), Ok(BudgetCheck::Fits));

    let zero_at_one = super::factory::new(
        SelectedMemory::Port(MemoryFake::with_bytes(
            MemoryBytes::from(0_u64),
            MemoryBytes::from(1_u64),
        )),
        MemoryBytes::from(0_u64),
        Recorder::default(),
    );
    assert_eq!(zero_at_one.check(), Ok(BudgetCheck::Exceeds));

    let at_max = super::factory::new(
        SelectedMemory::Port(MemoryFake::with_bytes(
            MemoryBytes::from(1024_u64),
            MemoryBytes::from(u64::MAX),
        )),
        MemoryBytes::from(u64::MAX - 1_u64),
        Recorder::default(),
    );
    assert_eq!(at_max.check(), Ok(BudgetCheck::Exceeds));
}

/// The caller's kit must record the outcome on exactly one completed budget check.
fn assert_budget_outcome(recorder: &Recorder, outcome: &'static str) {
    let snapshot = recorder.snapshot().expect("budget spans must balance");
    assert_eq!(snapshot.threads.len(), 1);
    let thread = &snapshot.threads[&std::thread::current().id()];
    let point = thread
        .points
        .get("query.budget.check")
        .expect("the supplied kit observed the production budget check");
    assert_eq!(point.calls, 1);
    assert_eq!(
        point.outcomes,
        std::collections::BTreeMap::from([(outcome, 1)])
    );
}

/// Each read reports one more resident byte until the probe becomes unreadable.
struct GrowingMemory<'a> {
    cap_lookups: &'a AtomicUsize,
    next: AtomicU64,
    last_readable: u64,
}

impl MemoryOutboundPort for GrowingMemory<'_> {
    fn budget(&self) -> Result<MemoryBytes, MemoryError> {
        let _previous = self.cap_lookups.fetch_add(1, Ordering::Relaxed);
        Err(MemoryError::NoneAvailable)
    }

    fn resident_bytes(&self) -> Result<MemoryBytes, MemoryError> {
        let used = self.next.fetch_add(1, Ordering::Relaxed);
        if used > self.last_readable {
            return Err(MemoryError::Unreadable {
                reason: MemoryFailure::from("probe disconnected".to_owned()),
            });
        }
        Ok(MemoryBytes::from(used))
    }
}

#[test]
fn reuses_the_cap_and_refreshes_usage_before_each_rule() {
    let limit = MemoryBytes::from(512_u64);
    let recorder = Recorder::default();
    let cap_lookups = AtomicUsize::new(0);
    let memory = GrowingMemory {
        cap_lookups: &cap_lookups,
        next: AtomicU64::new(512),
        last_readable: u64::MAX,
    };
    let guard = super::factory::new(SelectedMemory::Port(memory), limit, recorder.clone());
    assert_eq!(guard.check(), Ok(BudgetCheck::Fits));
    assert_eq!(guard.check(), Ok(BudgetCheck::Exceeds));

    assert_eq!(cap_lookups.load(Ordering::Relaxed), 0);
    let snapshot = recorder.snapshot().expect("balanced checks");
    let thread = &snapshot.threads[&std::thread::current().id()];
    let point = &thread.points["query.budget.check"];
    assert_eq!(point.calls, 2);
    assert_eq!(
        point.outcomes,
        std::collections::BTreeMap::from([("fits", 1), ("exceeds", 1)])
    );
}

#[test]
fn budget_compares_each_reading_and_preserves_probe_failure() {
    let recorder = Recorder::default();
    let cap_lookups = AtomicUsize::new(0);
    let probe = GrowingMemory {
        cap_lookups: &cap_lookups,
        next: AtomicU64::new(511),
        last_readable: 513,
    };
    check(&super::factory::new(
        SelectedMemory::Port(probe),
        MemoryBytes::from(512_u64),
        recorder.clone(),
    ));
    assert_eq!(cap_lookups.load(Ordering::Relaxed), 0);
    let snapshot = recorder.snapshot().expect("balanced checks");
    let point = &snapshot.threads[&std::thread::current().id()].points["query.budget.check"];
    assert_eq!(point.calls, 5);
    assert_eq!(
        point.outcomes,
        std::collections::BTreeMap::from([("fits", 2), ("exceeds", 1), ("read_error", 2)])
    );
}

fn check(service: &impl BudgetServicePort) {
    assert_eq!(service.check(), Ok(BudgetCheck::Fits));
    assert_eq!(service.budget(), Ok(BudgetCheck::Fits));
    assert_eq!(service.budget(), Ok(BudgetCheck::Exceeds));
    let failure = MemoryError::Unreadable {
        reason: MemoryFailure::from("probe disconnected".to_owned()),
    };
    assert_eq!(service.budget(), Err(failure));
    let message =
        ToolMessage::from("cannot read the machine's memory: probe disconnected".to_owned());
    assert_eq!(service.check(), Err(message));
}
