//! Behavioral proofs for [`super::service::ResidentBudget`].

use super::service::ResidentBudget;
use crate::outbound::memory::errors::MemoryError;
use crate::outbound::memory::fixtures::fake::MemoryFake;
use crate::outbound::memory::types::{MemoryBytes, MemoryFailure};
use instrumentation::recording::Recorder;
use ryo_engine::{BudgetCheck, RuleBudget as _};
use ryo_operators::RuleOrdinal;

#[test]
fn reports_fits_when_resident_bytes_are_within_budget() {
    let fake = MemoryFake::with_bytes(MemoryBytes::from(1000_u64), MemoryBytes::from(500_u64));
    let recorder = Recorder::default();
    let guard = ResidentBudget::new(fake, MemoryBytes::from(1000_u64), recorder.clone());

    assert_eq!(
        guard.check(RuleOrdinal::from(0_u32)),
        Ok(BudgetCheck::Fits),
        "resident bytes under budget must fit"
    );
    let snapshot = recorder
        .snapshot()
        .expect("budget probe must record balanced instrumentation spans");
    assert!(
        !snapshot.threads.is_empty(),
        "budget probe must record at least one instrumentation point"
    );
}

#[test]
fn reports_exceeds_when_resident_bytes_exceed_budget() {
    let fake = MemoryFake::with_bytes(MemoryBytes::from(1000_u64), MemoryBytes::from(1500_u64));
    let guard = ResidentBudget::new(fake, MemoryBytes::from(1000_u64), Recorder::default());

    assert_eq!(
        guard.check(RuleOrdinal::from(1_u32)),
        Ok(BudgetCheck::Exceeds),
        "resident bytes above budget must exceed"
    );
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
    let guard = ResidentBudget::new(fake, MemoryBytes::from(1000_u64), Recorder::default());

    let result = guard.check(RuleOrdinal::from(2_u32));
    assert!(
        matches!(result, Err(msg) if msg.as_ref().contains("proc unavailable")),
        "memory read failure must propagate diagnostic text"
    );
}

#[test]
fn enforces_exact_zero_and_u64_max_budget_boundaries_fail_closed() {
    // Exact equality fits; +1 byte exceeds.
    let at_cap = ResidentBudget::new(
        MemoryFake::with_bytes(MemoryBytes::from(1024_u64), MemoryBytes::from(1024_u64)),
        MemoryBytes::from(1024_u64),
        Recorder::default(),
    );
    assert_eq!(
        at_cap.check(RuleOrdinal::from(0_u32)),
        Ok(BudgetCheck::Fits)
    );

    let over_by_one = ResidentBudget::new(
        MemoryFake::with_bytes(MemoryBytes::from(1024_u64), MemoryBytes::from(1025_u64)),
        MemoryBytes::from(1024_u64),
        Recorder::default(),
    );
    assert_eq!(
        over_by_one.check(RuleOrdinal::from(0_u32)),
        Ok(BudgetCheck::Exceeds)
    );

    // Zero budget fits only at 0 resident bytes and refuses any non-zero usage including u64::MAX.
    let zero_at_zero = ResidentBudget::new(
        MemoryFake::with_bytes(MemoryBytes::from(0_u64), MemoryBytes::from(0_u64)),
        MemoryBytes::from(0_u64),
        Recorder::default(),
    );
    assert_eq!(
        zero_at_zero.check(RuleOrdinal::from(0_u32)),
        Ok(BudgetCheck::Fits)
    );

    let zero_at_one = ResidentBudget::new(
        MemoryFake::with_bytes(MemoryBytes::from(0_u64), MemoryBytes::from(1_u64)),
        MemoryBytes::from(0_u64),
        Recorder::default(),
    );
    assert_eq!(
        zero_at_one.check(RuleOrdinal::from(0_u32)),
        Ok(BudgetCheck::Exceeds)
    );

    let at_max = ResidentBudget::new(
        MemoryFake::with_bytes(MemoryBytes::from(1024_u64), MemoryBytes::from(u64::MAX)),
        MemoryBytes::from(u64::MAX - 1_u64),
        Recorder::default(),
    );
    assert_eq!(
        at_max.check(RuleOrdinal::from(0_u32)),
        Ok(BudgetCheck::Exceeds)
    );
}
