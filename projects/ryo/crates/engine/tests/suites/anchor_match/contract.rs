//! Check a captured byte-constrained projection.
use crate::structural;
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
use ryo_language::SyntaxProperty;
use ryo_language::walk::concepts::syntax_visit::interface::SyntaxVisitServicePort as _;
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

#[test]
fn requests_are_unique_and_ordered_by_start_end_and_property() {
    const PROPERTIES: [SyntaxProperty; 2] =
        [SyntaxProperty::BindingReads, SyntaxProperty::BindingWrites];
    let plans = [
        "match x: root where x.binding_writes = 1; emit x;",
        "match x: root where x.binding_reads = 1; emit x;",
        "match x: root where x.binding_reads = 2; emit x;",
    ]
    .map(|rule| structural::plan(rule).expect("contextual projection"));
    let program = pack_compile::factory::new(
        pack_compile::concepts::flow_compile::factory::new(&PROPERTIES, Off),
        Off,
    )
    .compile(&[], &plans)
    .expect("valid");
    let matcher = anchor_match::factory::new(
        anchor_match::concepts::guards::factory::new(Off),
        anchor_match::concepts::transitions::factory::new(Off),
        Off,
    );
    let coordinates = FileCoordinates::from((NameText::from("sample"), b"".as_slice()));
    let mut sink = matcher.open(&program, b"abc".as_slice().into(), &coordinates);
    sink.enter(structural::root());
    let mut child = structural::root();
    child.id = 1;
    sink.visit_leaf(child, 1);
    child.id = 2;
    child.start = 1;
    child.ordinal = 1;
    child.significant = 1;
    sink.visit_leaf(child, 2);
    sink.leave(3);
    let mut reads = Vec::new();
    let _comments = sink.requests(&mut reads).expect("complete stream");
    let keys = reads
        .iter()
        .map(|read| {
            (
                u32::from(read.span.start),
                u32::from(read.span.end),
                read.property,
            )
        })
        .collect::<Vec<_>>();
    let expected = [(0, 1), (0, 3), (1, 2)]
        .into_iter()
        .flat_map(|(lo, hi)| PROPERTIES.map(|property| (lo, hi, property)))
        .collect::<Vec<_>>();
    assert_eq!(keys, expected);
    assert_eq!(sink.finish().expect("balanced").len(), 9);
}
