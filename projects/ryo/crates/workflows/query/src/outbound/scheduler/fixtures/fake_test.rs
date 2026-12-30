//! Contract verification for `SchedulerFake`.

use super::{ContractItems, SchedulerFake};
use crate::outbound::scheduler::types::{ItemIndex, OpenWorkerState, StepVerdict};

#[test]
fn scheduler_fake_passes_port_contract() {
    let fake = SchedulerFake::new(
        |_: &ContractItems| OpenWorkerState::Ready(Vec::new()),
        |input: &ContractItems, state: &mut Vec<usize>, idx: ItemIndex| {
            if let Some(&value) = input.0.get(idx.0) {
                state.push(value);
            }
            StepVerdict::Continue
        },
        ContractItems,
        || ContractItems(Vec::new()),
    );
    crate::outbound::scheduler::fixtures::contract::check(&fake);
}
