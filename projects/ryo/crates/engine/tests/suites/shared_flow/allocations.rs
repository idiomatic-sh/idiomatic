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
    let plan =
        structural::plan("match x: root where x.source = abc; emit x suppress attributes(whole);")
            .expect("fixture");
    let compiler = pack_compile::factory::new(Off);
    let program = compiler.compile(&[plan]).expect("valid");
    let _profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    {
        let worker = shared_flow::factory::new(
            &Document,
            &Whole,
            anchor_match::factory::new(anchor_match::concepts::transitions::factory::new(Off), Off),
            Off,
        );
        for _ in 0_u8..2 {
            let hit = worker
                .execute(&program, "src/lib.rs".into(), b"abc".as_slice().into())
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
        }
    }
    let after = HeapStats::get();
    assert_eq!(after.curr_bytes, before.curr_bytes);
    assert!(
        after.total_blocks - before.total_blocks <= 32,
        "allocation budget exceeded"
    );
}
