//! Check a captured byte-constrained projection.
use crate::structural::{self, Document, Whole};
use instrumentation::Off;
use ryo_engine::anchor_match;
use ryo_engine::pack_compile::{
    self, interface::PackCompileServicePort as _, schema::BoundCandidate,
};
use ryo_engine::shared_flow::{self, interface::SharedFlowServicePort as _};
#[test]
fn bound_projection() {
    let plan =
        structural::plan("match x: root where x.source = abc; emit x suppress attributes(whole);")
            .expect("fixture");
    let compiler = pack_compile::factory::new(
        pack_compile::concepts::flow_compile::factory::new(&[], Off),
        Off,
    );
    let program = compiler.compile(&[], &[plan]).expect("valid");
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
