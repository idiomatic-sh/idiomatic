//! Trace one grammar through the structural compiler and projected output.
use super::interface::{AnchorMatchServicePort as _, AnchorSinkServicePort};
use crate::pack_compile::{self, interface::PackCompileServicePort as _, service_test::lower};
use instrumentation::Off;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_visit::{
    interface::SyntaxVisitServicePort as _, schema::SyntaxNode,
};

#[test]
fn closes_correlated_reductions_and_emits_captured_children() {
    let plans=[
        "match x: list { first member: y: item, count(member: item) = 2, not exists contains gap }; emit y;",
        "match x: list { last member: y: item }; emit y;",
        "match x: item {after item} within nearest list; emit x;",
        "match x: item where x.source = b and x.start_line = 2 and x.op = plus; emit x;",
        "match x: list {not exists contains item}; emit x;",
        "step peel = wrap.inner; match x: root {member: through(peel)* y: list}; emit y;",
        "match x: list {count(member: item) > 2}; emit x;",
    ].map(lower);
    let program = pack_compile::factory::new(Off)
        .compile(&plans)
        .expect("compile");
    let matcher = super::factory::new(Off);
    let sink = matcher.open(&program, b"a\nb".as_slice().into());
    check(sink);
}
fn check(mut sink: impl AnchorSinkServicePort) {
    let node = |id, kind, field, start, tag| SyntaxNode {
        id,
        kind,
        field,
        start,
        ordinal: 0,
        tag,
    };
    sink.enter(node(0, 0, 0, 0, 0));
    sink.enter(node(1, 3, 1, 0, 0));
    sink.enter(node(2, 1, 2, 0, 0));
    sink.enter(node(3, 2, 1, 0, 0));
    sink.leave(1);
    sink.enter(node(4, 2, 1, 2, 6));
    sink.leave(3);
    sink.leave(3);
    sink.leave(3);
    sink.leave(3);
    let mut actual: Vec<_> = sink
        .finish()
        .expect("balanced")
        .iter()
        .map(|hit| (hit.rule, hit.id, hit.start, hit.end))
        .collect();
    actual.sort_unstable();
    assert_eq!(
        actual,
        [
            (0, 3, 0, 1),
            (1, 4, 2, 3),
            (2, 4, 2, 3),
            (3, 4, 2, 3),
            (5, 2, 0, 3)
        ]
    );
}

#[test]
fn refuses_unbalanced_stream() {
    let program = pack_compile::factory::new(Off).compile(&[]).expect("empty");
    let matcher = super::factory::new(Off);
    let mut sink = matcher.open(&program, b"".as_slice().into());
    sink.leave(0);
    assert!(matches!(sink.finish(), Err(WalkError::Library)));
}
