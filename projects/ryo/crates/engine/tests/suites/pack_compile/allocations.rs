//! Check a captured byte-constrained projection.
use crate::structural;
use dhat::{HeapStats, Profiler};
use instrumentation::Off;
use ryo_engine::anchor_match::schema::FileCoordinates;
use ryo_engine::anchor_match::{
    self,
    interface::{AnchorMatchServicePort as _, AnchorSinkServicePort as _},
};
use ryo_engine::pack_compile::{
    self,
    interface::PackCompileServicePort as _,
    schema::{AnchorHit, Capture},
};
use ryo_language::NameText;
use ryo_language::walk::concepts::syntax_visit::interface::SyntaxVisitServicePort as _;
#[test]
fn allocation_budget() {
    if !crate::isolated(concat!(module_path!(), "::allocation_budget")) {
        return;
    }
    let plan =
        structural::plan("match x: root where x.source = abc; emit x suppress attributes(whole);")
            .expect("fixture");
    let compiler = pack_compile::factory::new(
        pack_compile::concepts::flow_compile::factory::new(&[], Off),
        Off,
    );
    let _profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    {
        let program = compiler
            .compile(&[], std::slice::from_ref(&plan))
            .expect("valid");
        let matcher = anchor_match::factory::new(
            anchor_match::concepts::guards::factory::new(Off),
            anchor_match::concepts::transitions::factory::new(Off),
            Off,
        );
        let coordinates = FileCoordinates::from((NameText::from("sample"), b"".as_slice()));
        let mut sink = matcher.open(&program, b"abc".as_slice().into(), &coordinates);
        sink.enter(structural::root());
        sink.leave(3);
        structural::require_no_requests(&mut sink).expect("structural projection");
        let hit = sink.finish().expect("balanced");
        assert_eq!(
            hit,
            [AnchorHit {
                rule: 0,
                bindings: vec![Capture {
                    field_index: 0_u32.into(),
                    slot: 0_usize.into(),
                    id: 0,
                    start: 0,
                    end: 3
                }]
            }]
        );
    }
    let after = HeapStats::get();
    assert_eq!(after.curr_bytes, before.curr_bytes);
    assert!(
        after.total_blocks - before.total_blocks <= 32,
        "allocation budget exceeded {}",
        after.total_blocks - before.total_blocks
    );
}
