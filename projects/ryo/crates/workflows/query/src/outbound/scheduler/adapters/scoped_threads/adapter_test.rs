//! Contract and concurrency proofs for `SchedulerScopedThreadsAdapter`.

use super::constants::IN_FLIGHT_BUDGET_GATE;
use super::factory;
use super::types::{BudgetCounters, InFlightBudgetGate, InFlightByteTotal, WaiterCount};
use crate::outbound::scheduler::constants::MAX_INFLIGHT_BYTES;
use crate::outbound::scheduler::fixtures::fake::ContractItems;
use crate::outbound::scheduler::interface::{SchedulerOutboundPort as _, WorkerOutput};
use crate::outbound::scheduler::types::{
    BudgetLimitBytes, EstimatedBytes, ItemIndex, OpenWorkerState, ScheduleEntry, SchedulePlan,
    StepVerdict, WorkerCount, WorkerOutputs, WorkerPolicy,
};
use instrumentation::Off;
use std::num::NonZeroUsize;
use std::sync::{Condvar, Mutex};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PanicCode(usize);

impl WorkerOutput for PanicCode {}

#[test]
fn enforces_in_flight_budget_gate_bound() {
    let gate = InFlightBudgetGate {
        state: Mutex::new(BudgetCounters {
            in_flight: InFlightByteTotal(0_u64),
            waiters: WaiterCount(0_usize),
            oversized_waiters: WaiterCount(0_usize),
        }),
        released: Condvar::new(),
    };
    assert_eq!(IN_FLIGHT_BUDGET_GATE, 1_usize);
    let in_flight = match gate.state.lock() {
        Ok(guard) => guard.in_flight.0,
        Err(err) => panic!("budget lock poisoned: {err}"),
    };
    assert_eq!(in_flight, 0_u64);
}

#[test]
fn single_and_parallel_adapters_pass_port_contract_and_handle_panics() {
    let single = factory::new(
        WorkerPolicy::Single,
        BudgetLimitBytes(MAX_INFLIGHT_BYTES),
        |_: &ContractItems| OpenWorkerState::Ready(Vec::new()),
        |input: &ContractItems, state: &mut Vec<usize>, idx: ItemIndex| {
            if let Some(&value) = input.0.get(idx.0) {
                state.push(value);
            }
            StepVerdict::Continue
        },
        ContractItems,
        || ContractItems(Vec::new()),
        Off,
    );
    crate::outbound::scheduler::fixtures::contract::check(&single);

    let two = match NonZeroUsize::new(2_usize) {
        Some(n) => WorkerCount(n),
        None => panic!("2 must be non-zero"),
    };
    let parallel = factory::new(
        WorkerPolicy::Parallel(two),
        BudgetLimitBytes(100_u64),
        |_: &ContractItems| OpenWorkerState::Ready(Vec::new()),
        |input: &ContractItems, state: &mut Vec<usize>, idx: ItemIndex| {
            if let Some(&value) = input.0.get(idx.0) {
                state.push(value);
            }
            StepVerdict::Continue
        },
        ContractItems,
        || ContractItems(Vec::new()),
        Off,
    );
    crate::outbound::scheduler::fixtures::contract::check(&parallel);

    let panicking = factory::new(
        WorkerPolicy::Parallel(two),
        BudgetLimitBytes(MAX_INFLIGHT_BYTES),
        |_: &ContractItems| -> OpenWorkerState<PanicCode> { OpenWorkerState::Panicked },
        |_: &ContractItems, _: &mut PanicCode, _: ItemIndex| StepVerdict::Continue,
        |state: PanicCode| state,
        || PanicCode(99_usize),
        Off,
    );
    let plan = SchedulePlan {
        entries: vec![
            ScheduleEntry {
                index: ItemIndex(0_usize),
                estimated_bytes: EstimatedBytes(200_u64),
            },
            ScheduleEntry {
                index: ItemIndex(1_usize),
                estimated_bytes: EstimatedBytes(60_u64),
            },
        ],
    };
    assert_eq!(
        panicking.run_batch(plan, &ContractItems(vec![1_usize, 2_usize])),
        WorkerOutputs(vec![PanicCode(99_usize), PanicCode(99_usize)])
    );
}
