use crate::builder;
use dhat::Profiler;
use instrumentation::Off;
use ryo_replay::Capture;
use ryo_tree::tree_events::interface::TreeEventsServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort as _;
use ryo_tree::trees::interface::TreesServicePort as _;
use std::path::Path;

/// Each row records the element count and the allocation requests observed at that size.
#[derive(serde::Deserialize)]
struct Sample {
    elements: u32,
    allocation_requests: u64,
}
/// Frozen independent measurements, consumed in their original order.
#[derive(serde::Deserialize)]
struct Budget {
    samples: Vec<Sample>,
}
#[test]
fn writer_growth_on_reused_columns() {
    if !crate::isolated(concat!(module_path!(), "::writer_growth_on_reused_columns")) {
        return;
    }
    let root = Capture::manifest(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tree_write/writer-reference"),
    );
    let capture = Capture::load(&root).unwrap();
    let input = std::str::from_utf8(capture.only_input().unwrap()).unwrap();
    let budget: Budget = toml::from_str(input).unwrap();
    assert_eq!(
        budget
            .samples
            .iter()
            .map(|row| row.elements)
            .collect::<Vec<_>>(),
        [256, 1024]
    );
    let _prof = Profiler::builder().testing().build();
    let mut tree = crate::trees(Off).empty();
    builder::token_file(&mut tree, 1024);
    for Sample {
        elements: size,
        allocation_requests: limit,
    } in budget.samples
    {
        let before = crate::blocks();
        let before_live = crate::live_bytes();
        builder::token_file(&mut tree, size);
        builder::read(&tree, size);
        let actual = crate::blocks() - before;
        let after_live = crate::live_bytes();
        assert!(
            actual <= limit,
            "size={size} allocations={actual} reference={limit}"
        );
        assert_eq!(
            after_live, before_live,
            "reused tree write at size={size} must not retain heap bytes: before={before_live} after={after_live}"
        );
    }
}
#[test]
fn constant_file_allocations() {
    if !crate::isolated(concat!(module_path!(), "::constant_file_allocations")) {
        return;
    }
    let _prof = Profiler::builder().testing().build();
    let mut tree = crate::trees(Off).empty();
    let mut file = |n: u32| {
        let writer_state = tree.writer(1.into());
        for i in 0..n {
            writer_state.enter_node(0.into(), 0.into(), i.into());
            writer_state.leave_node((i + 1).into());
        }
        builder::read(writer_state.finished(), n);
    };
    file(1024);
    let costs = [256, 1024].map(|n| {
        let before = crate::blocks();
        let before_live = crate::live_bytes();
        file(n);
        let after_live = crate::live_bytes();
        assert_eq!(
            after_live, before_live,
            "reused file write at n={n} must not retain heap bytes: before={before_live} after={after_live}"
        );
        crate::blocks() - before
    });
    assert_eq!(costs[0], costs[1]);
}
