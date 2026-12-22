//! Check a captured byte-constrained projection.
use dhat::{HeapStats, Profiler};
use instrumentation::Off;
use ryo_ryoql::pattern::types::PatternLibrary;
use ryo_ryoql::{
    pattern::{self, interface::PatternServicePort as _},
    query_tokens,
};
#[test]
fn allocation_budget() {
    if !crate::isolated(concat!(module_path!(), "::allocation_budget")) {
        return;
    }
    let parser = pattern::factory::new(
        query_tokens::factory::new(Off),
        PatternLibrary::default(),
        Off,
    );
    let _profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    {
        let result = parser
            .parse("match x: root where x.source = abc; emit x suppress cover(whole);".into())
            .expect("structural pattern");
        assert_eq!(result.first.emit.as_ref(), "x");
        assert_eq!(result.first.root.properties.len(), 1);
    }
    let after = HeapStats::get();
    assert_eq!(after.curr_bytes, before.curr_bytes);
    assert!(
        after.total_blocks - before.total_blocks <= 32,
        "allocation budget exceeded"
    );
}
