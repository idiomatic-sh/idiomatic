//! Allocation benchmark proving scalar single-entry `ValidationService::validate` performs zero heap allocations.

use dhat::{HeapStats, Profiler};
use instrumentation::Off;
use ryo_bindings::binding::types::{
    ParamKey, ParamValue, Request, ScriptEntry, ScriptFile, Source,
};
use ryo_bindings::validation::interface::ValidationServicePort as _;
use std::collections::BTreeMap;
use std::hint;

/// Build a single-entry scalar request before opening the heap profiler.
fn scalar_request() -> Request {
    Request {
        entries: vec![ScriptEntry {
            id: "demo/r0".into(),
            path: ScriptFile::from("rules/r0.star"),
            source: Source::from("QUERY = query(select.ast(\"ident\"))"),
            params: BTreeMap::from([(ParamKey::from("target"), ParamValue::from("eval"))]),
        }],
        libraries: BTreeMap::new(),
    }
}

/// Verify single-entry scalar request validation allocates zero heap blocks.
fn measure_single_entry_validation() {
    let service = ryo_bindings::factory::new(Off);
    let request = scalar_request();
    let profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    let verdict = hint::black_box(service.validate(&request));
    let live = HeapStats::get();
    assert_eq!(verdict, Ok(()));
    let after = HeapStats::get();
    drop(profiler);
    assert_eq!(
        live.total_blocks.saturating_sub(before.total_blocks),
        0_u64,
        "single-entry scalar validation must allocate zero heap blocks"
    );
    assert_eq!(
        after.curr_bytes, before.curr_bytes,
        "single-entry scalar validation must retain zero live heap bytes"
    );
    ryo_replay::emit_allocation_sample(
        "validation/single_entry",
        after.max_bytes.saturating_sub(before.curr_bytes),
        live.total_blocks.saturating_sub(before.total_blocks),
        live.total_bytes.saturating_sub(before.total_bytes),
    );
}

ryo_replay::allocation_cases! {
    fn single_entry_validation_allocates_zero_blocks() {
        measure_single_entry_validation();
    }
}
