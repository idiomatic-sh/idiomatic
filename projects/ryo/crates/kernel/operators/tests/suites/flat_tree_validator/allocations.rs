//! Bounded heap allocation proof for steady-state `flat_tree_validator` validation.

use crate::composition;
use dhat::{HeapStats, Profiler};
use instrumentation::Off;
use ryo_language::Flag;
use ryo_operators::flat_tree_validator;
use std::hint;

/// Prove steady-state single-root tree validation and monotonic span validation allocate zero blocks.
fn measure_flat_tree_validation() {
    let service = flat_tree_validator::factory::new(Off);
    let check = composition::prepare_flat_tree_validation(service);

    let profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    {
        let ok = hint::black_box(check());
        assert_eq!(ok, Flag::Raised);
    }
    let after = HeapStats::get();
    drop(profiler);
    assert_eq!(after.curr_bytes, before.curr_bytes);
    assert_eq!(
        after.total_blocks,
        before.total_blocks,
        "steady-state flat tree validation allocated {} blocks",
        after.total_blocks - before.total_blocks
    );
}

ryo_replay::allocation_cases! {
    fn steady_state_flat_tree_validator_allocates_zero_blocks() {
        measure_flat_tree_validation();
    }
}
