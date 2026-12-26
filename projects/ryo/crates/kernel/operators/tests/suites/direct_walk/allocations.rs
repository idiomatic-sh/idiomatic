//! Bounded heap allocation proof for `direct_walk` preorder traversal.

use crate::composition::{self, FixtureProvider};
use dhat::{HeapStats, Profiler};
use instrumentation::Off;
use std::hint;

/// Measure `direct_walk` preorder traversal with a fresh heap profiler.
fn measure_direct_walk() {
    let source = include_str!("../../fixtures/direct_walk/preorder/input.txt").trim();
    let provider = FixtureProvider::for_source(source.as_bytes());

    let profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    {
        let (visited, parses) = hint::black_box(
            composition::run_direct_walk(
                hint::black_box(provider),
                source.as_bytes(),
                composition::parse_selection(),
                Off,
                Off,
            )
            .expect("measured direct_walk"),
        );
        assert_eq!(visited, 2);
        assert_eq!(parses, 1);
    }
    let after = HeapStats::get();
    drop(profiler);
    assert_eq!(after.curr_bytes, before.curr_bytes);
    assert!(
        after.total_blocks - before.total_blocks <= 16,
        "allocation budget exceeded: {} blocks",
        after.total_blocks - before.total_blocks
    );
}

ryo_replay::allocation_cases! {
    fn preorder_walk_fits_allocation_budget() {
        measure_direct_walk();
    }
}
