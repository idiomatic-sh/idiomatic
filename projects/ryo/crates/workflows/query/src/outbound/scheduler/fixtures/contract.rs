//! Shared behavioral contract that every `SchedulerOutboundPort` adapter and fake must pass.

use super::super::interface::SchedulerOutboundPort;
use super::super::types::{EstimatedBytes, ItemIndex, ScheduleEntry, SchedulePlan};
use super::fake::ContractItems;

/// Verify that `adapter` processes every scheduled index and returns deterministic outputs.
pub(crate) fn check(adapter: &impl SchedulerOutboundPort<ContractItems, Output = ContractItems>) {
    let input = ContractItems(vec![10_usize, 20_usize, 30_usize, 40_usize]);
    let plan = SchedulePlan {
        entries: vec![
            ScheduleEntry {
                index: ItemIndex(0_usize),
                estimated_bytes: EstimatedBytes(10_u64),
            },
            ScheduleEntry {
                index: ItemIndex(1_usize),
                estimated_bytes: EstimatedBytes(40_u64),
            },
            ScheduleEntry {
                index: ItemIndex(2_usize),
                estimated_bytes: EstimatedBytes(20_u64),
            },
            ScheduleEntry {
                index: ItemIndex(3_usize),
                estimated_bytes: EstimatedBytes(30_u64),
            },
        ],
    };
    let outputs = adapter.run_batch(plan, &input);
    let mut visited: Vec<usize> = outputs.0.into_iter().flat_map(|items| items.0).collect();
    visited.sort_unstable();
    assert_eq!(visited, vec![10_usize, 20_usize, 30_usize, 40_usize]);
}
