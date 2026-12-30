//! Contract verification for `SchedulerFake`.

use super::SchedulerFake;
use crate::outbound::scheduler::types::{ItemIndex, OpenWorkerState, StepVerdict};

#[test]
fn scheduler_fake_passes_port_contract() {
    let fake = SchedulerFake::new(
        |_: &Vec<usize>| OpenWorkerState::Ready(Vec::new()),
        |input: &Vec<usize>, state: &mut Vec<usize>, idx: ItemIndex| {
            if let Some(&value) = input.get(idx.0) {
                state.push(value);
            }
            StepVerdict::Continue
        },
        |state: Vec<usize>| state,
        Vec::new,
    );
    crate::outbound::scheduler::fixtures::contract::check(&fake);
}
