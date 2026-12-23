//! Check a captured byte-constrained projection.
use crate::structural::{self, Document, Whole};
use dhat::{HeapStats, Profiler};
use instrumentation::Off;
use ryo_engine::anchor_match;
use ryo_engine::pack_compile::{
    self, interface::PackCompileServicePort as _, schema::BoundCandidate,
};
use ryo_engine::shared_flow::{self, interface::SharedFlowServicePort as _};
#[test]
fn allocation_budget() {
    if !crate::isolated(concat!(module_path!(), "::allocation_budget")) {
        return;
    }
    let plan = structural::plan(
        r#"match x: root where x.string_decoded = "abc"; emit x suppress attributes(whole);"#,
    )
    .expect("fixture");
    let compiler = pack_compile::factory::new(
        pack_compile::concepts::flow_compile::factory::new(&[], Off),
        Off,
    );
    let program = compiler.compile(&[], &[plan]).expect("valid");
    let _profiler = Profiler::builder().testing().build();

    let worker = shared_flow::factory::new(
        shared_flow::concepts::directives::factory::new(Off),
        shared_flow::concepts::flow_reachability::factory::new(Off),
        &Document,
        &Whole,
        anchor_match::factory::new(
            anchor_match::concepts::guards::factory::new(Off),
            anchor_match::concepts::transitions::factory::new(Off),
            Off,
        ),
        Off,
    );
    let run = |file: &str| {
        let hit = worker
            .execute(&program, file.into(), b"abc".as_slice().into())
            .expect("published");
        assert_eq!(
            hit,
            [BoundCandidate {
                rule: 0,
                id: 0,
                start: 0,
                end: 3
            }]
        );
    };
    run("src/first.rs");
    let before = HeapStats::get();
    run("src/second.rs");
    let after = HeapStats::get();
    assert_eq!(after.curr_bytes, before.curr_bytes);
    let miss = worker
        .execute(&program, "src/third.rs".into(), b"def".as_slice().into())
        .expect("different file");
    assert_eq!(miss, []);
    drop(miss);
    let distinct = HeapStats::get();
    // The file-local spelling catalog resets per file, so distinct spellings retain no extra bytes.
    assert_eq!(distinct.curr_bytes, after.curr_bytes);
    run("src/fourth.rs");
    assert_eq!(HeapStats::get().curr_bytes, distinct.curr_bytes);
    assert!(
        after.total_blocks - before.total_blocks <= 32,
        "allocation budget exceeded"
    );
}
