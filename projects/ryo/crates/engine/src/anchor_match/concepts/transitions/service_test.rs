//! Exercise production transitions through the parser-facing sink.
use super::interface::TransitionsServicePort;
use crate::anchor_match;
use crate::anchor_match::interface::{AnchorMatchServicePort as _, AnchorSinkServicePort as _};
use crate::anchor_match::schema::FileCoordinates;
use crate::pack_compile::{self, interface::PackCompileServicePort as _, service_test};
use instrumentation::Off;
use ryo_language::NameText;
use ryo_language::walk::concepts::syntax_stream::schema::CommentDemand;
use ryo_language::walk::concepts::syntax_visit::schema::SiblingSignificance;
use ryo_language::walk::concepts::syntax_visit::{
    interface::SyntaxVisitServicePort as _, schema::SyntaxNode,
};

fn check(service: impl TransitionsServicePort) {
    let plan = service_test::lower("match root { contains x: item }; emit x;");
    let program = pack_compile::factory::new(
        pack_compile::concepts::flow_compile::factory::new(&[], Off),
        Off,
    )
    .compile(&[], &[plan])
    .expect("program");
    let matcher = anchor_match::factory::new(
        anchor_match::concepts::guards::factory::new(Off),
        service,
        Off,
    );
    let coordinates = FileCoordinates::from((NameText::from("sample"), b"".as_slice()));
    let mut sink = matcher.open(&program, b"".as_slice().into(), &coordinates);
    for (id, kind) in [(0, 0), (1, 2)] {
        sink.enter(SyntaxNode {
            id,
            kind,
            field: 0,
            ordinal: 0,
            significance: SiblingSignificance::Significant,
            significant: 0,
            start: 0,
            tag: 0,
        });
    }
    sink.leave(0);
    sink.leave(0);
    assert_eq!(sink.requests(&mut Vec::new()), Ok(CommentDemand::Dormant));
    let hits = sink.finish().expect("balanced");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].bindings[0].id, 1);
}

#[test]
fn descendant_subscription_includes_the_direct_child() {
    check(super::factory::new(Off));
}
