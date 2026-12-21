//! Contract, policy-calculation, and live-host tests for `MemorySysinfoAdapter`.
use super::adapter;
use crate::outbound::memory::errors::MemoryError;
use crate::outbound::memory::fixtures::fake::NoopInstruments;
use crate::outbound::memory::interface::MemoryOutboundPort as _;
use crate::outbound::memory::types::{BudgetBasisPoints, MemoryBudget, MemoryBytes};
use instrumentation::recording::Recorder;
#[cfg(target_os = "linux")]
use sysinfo::Pid;
use sysinfo::System;

#[test]
fn resident_memory_inspects_the_current_process() {
    #[cfg(target_os = "linux")]
    let expected = std::fs::read_link("/proc/self")
        .expect("mounted procfs identifies this process")
        .to_str()
        .expect("numeric procfs link")
        .parse::<Pid>()
        .expect("procfs PID");
    #[cfg(not(target_os = "linux"))]
    let expected = sysinfo::get_current_pid().expect("platform PID");

    assert_eq!(
        adapter::current_pid_for_test().expect("resolve PID"),
        expected
    );
    let mut system = System::new();
    let process = adapter::current_process_for_test(&mut system).expect("refresh current process");
    assert_eq!(process.pid(), expected);
}

#[test]
fn passes_contract() {
    let adapter = super::factory::new(MemoryBudget::Machine, NoopInstruments);
    crate::outbound::memory::fixtures::contract::check(&adapter);

    let unbounded = super::factory::new(MemoryBudget::Unbounded, NoopInstruments);
    crate::outbound::memory::fixtures::contract::check(&unbounded);
}

#[test]
fn budget_policies_and_error_cases() {
    let recorder = Recorder::default();
    let fraction = super::factory::new(
        MemoryBudget::FractionOfTotal(BudgetBasisPoints::from(2_500_u16)),
        recorder.clone(),
    );
    let quarter = fraction.budget().expect("25% of total memory resolves");
    assert!(
        u64::from(quarter) > 0_u64,
        "quarter of host memory is positive"
    );
    let _resident = fraction.resident_bytes().expect("resident bytes read");

    let snapshot = recorder.snapshot().expect("balanced memory spans");
    assert!(
        snapshot
            .threads
            .values()
            .any(|thread_snap| thread_snap.points.contains_key("memory.budget")),
        "recorder must capture memory.budget"
    );

    let unbounded = adapter::resolve_budget_for_test(
        MemoryBudget::Unbounded,
        MemoryBytes::from(0_u64),
        MemoryBytes::from(0_u64),
    );
    assert_eq!(unbounded, Ok(MemoryBytes::from(u64::MAX)));

    let none_machine = adapter::resolve_budget_for_test(
        MemoryBudget::Machine,
        MemoryBytes::from(0_u64),
        MemoryBytes::from(1024_u64),
    );
    assert_eq!(none_machine, Err(MemoryError::NoneAvailable));

    let too_much = adapter::resolve_budget_for_test(
        MemoryBudget::Bytes(MemoryBytes::from(2048_u64)),
        MemoryBytes::from(1024_u64),
        MemoryBytes::from(4096_u64),
    );
    assert_eq!(
        too_much,
        Err(MemoryError::MoreThanAvailable {
            asked: MemoryBytes::from(2048_u64),
            available: MemoryBytes::from(1024_u64),
        })
    );

    let clamped_half = adapter::resolve_budget_for_test(
        MemoryBudget::FractionOfTotal(BudgetBasisPoints::from(5_000_u16)),
        MemoryBytes::from(1024_u64),
        MemoryBytes::from(8_000_u64),
    );
    assert_eq!(
        clamped_half,
        Ok(MemoryBytes::from(1024_u64)),
        "FractionOfTotal clamps to available memory when fraction exceeds available"
    );

    let unclamped_half = adapter::resolve_budget_for_test(
        MemoryBudget::FractionOfTotal(BudgetBasisPoints::from(5_000_u16)),
        MemoryBytes::from(6_000_u64),
        MemoryBytes::from(8_000_u64),
    );
    assert_eq!(
        unclamped_half,
        Ok(MemoryBytes::from(4_000_u64)),
        "FractionOfTotal returns requested fraction when within available memory"
    );

    let zero_available_fraction = adapter::resolve_budget_for_test(
        MemoryBudget::FractionOfTotal(BudgetBasisPoints::from(5_000_u16)),
        MemoryBytes::from(0_u64),
        MemoryBytes::from(8_000_u64),
    );
    assert_eq!(
        zero_available_fraction,
        Err(MemoryError::NoneAvailable),
        "FractionOfTotal rejects zero available memory"
    );

    let over_fraction = adapter::resolve_budget_for_test(
        MemoryBudget::FractionOfTotal(BudgetBasisPoints::from(15_000_u16)),
        MemoryBytes::from(1024_u64),
        MemoryBytes::from(8_000_u64),
    );
    assert_eq!(
        over_fraction,
        Err(MemoryError::MoreThanAvailable {
            asked: MemoryBytes::from(12_000_u64),
            available: MemoryBytes::from(8_000_u64),
        })
    );
}

#[test]
fn factory_preserves_explicit_and_unbounded_limits() {
    let bytes = MemoryBytes::from(443_u64);
    for (policy, expected) in [
        (MemoryBudget::Bytes(bytes), bytes),
        (MemoryBudget::Unbounded, MemoryBytes::from(u64::MAX)),
    ] {
        let adapter = super::factory::new(policy, NoopInstruments);
        assert_eq!(adapter.budget(), Ok(expected));
    }
}
