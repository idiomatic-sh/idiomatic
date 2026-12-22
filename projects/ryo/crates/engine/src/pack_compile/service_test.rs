//! Compile written patterns against a small closed grammar.
use super::interface::PackCompileServicePort;
use super::schema::ScheduleError;
use crate::anchor_match::schema::FileCoordinates;
use crate::anchor_match::{
    self,
    interface::{AnchorMatchServicePort as _, AnchorSinkServicePort as _},
};
use instrumentation::Off;
use ryo_language::NameText;
use ryo_language::SyntaxProperty;
use ryo_language::walk::concepts::syntax_stream::schema::CommentDemand;
use ryo_language::walk::concepts::syntax_visit::{
    interface::SyntaxVisitServicePort as _,
    schema::{ChildKinds, SyntaxNode},
};
use ryo_plan::pattern_plan::{self, interface::PatternPlanServicePort as _, types::MatchPlan};
use ryo_relations::description::types::{FieldWord, KindVocabulary, KindWord, LanguageName};
use ryo_ryoql::pattern::types::PatternLibrary;
use ryo_ryoql::{pattern, query_tokens};

pub(crate) fn lower(source: &str) -> MatchPlan {
    let vocabulary = KindVocabulary {
        roots: Vec::new(),
        language: LanguageName::from(String::from("unit")),
        kinds: ["root", "list", "item", "wrap", "gap", "word", "plus"]
            .map(|name| KindWord::from(name.to_owned()))
            .to_vec(),
        fields: ["", "member", "inner"]
            .map(|name| FieldWord::from(name.to_owned()))
            .to_vec(),
        fixed: Vec::new(),
    };
    pattern_plan::factory::new(
        pattern::factory::new(
            query_tokens::factory::new(Off),
            PatternLibrary::default(),
            Off,
        ),
        Off,
    )
    .lower(source.into(), &vocabulary, 5_usize.into())
    .expect("valid shape")
}

#[test]
fn wrapper_above_every_matched_kind_can_forward_a_witness() {
    let plan =
        lower("step peel = wrap.inner; match x: root {member: through(peel)* y: list}; emit y;");
    let program = super::factory::new(super::concepts::flow_compile::factory::new(&[], Off), Off)
        .compile(&[plan])
        .expect("wrapper kind 3 above root and list");
    let matcher = anchor_match::factory::new(
        anchor_match::concepts::guards::factory::new(Off),
        anchor_match::concepts::transitions::factory::new(Off),
        Off,
    );
    let coordinates = FileCoordinates::from(NameText::from("sample"));
    let mut sink = matcher.open(&program, b"x".as_slice().into(), &coordinates);
    for (id, kind, field) in [(0, 0, 0), (1, 3, 1), (2, 1, 2)] {
        sink.enter(SyntaxNode {
            id,
            kind,
            field,
            start: 0,
            ordinal: 0,
            trivia: false,
            significant: 0,
            tag: 0,
        });
    }
    for _ in 0_usize..3 {
        sink.leave(1);
    }
    assert_eq!(sink.requests(&mut Vec::new()), Ok(CommentDemand::Dormant));
    let hits = sink.finish().expect("balanced");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].bindings[0].id, 2);
}

#[test]
fn shares_terminals_across_machine_words() {
    check(&super::factory::new(
        super::concepts::flow_compile::factory::new(&[], Off),
        Off,
    ));
}
fn check(compiler: &impl PackCompileServicePort) {
    let plans = vec![lower("match n: list { member: item }; emit n;"); 70];
    let program = compiler.compile(&plans).expect("compile pack");
    assert_eq!(program.code.len(), 2);
    assert_eq!(program.code[1].emit.0, [u64::MAX, 63]);
}

#[test]
fn schedules_ancestor_that_requires_future_bytes() {
    let plan = lower("match n: item within nearest a: list where a.source = word; emit n;");
    let program = super::factory::new(super::concepts::flow_compile::factory::new(&[], Off), Off)
        .compile(&[plan])
        .expect("delayed ancestor");
    assert!(program.code[1].delayed);
}

#[test]
fn invalid_byte_patterns_fail_before_any_visit() {
    for test in [
        r#"n.matches = "[""#,
        r#"n.capture = "abc""#,
        r#"n.capture = "(a)?b""#,
        r#"n.capture = "(a)|(b)""#,
    ] {
        let plan = lower(&format!("match n: token word where {test}; emit n;"));
        assert!(matches!(
            super::factory::new(super::concepts::flow_compile::factory::new(&[], Off), Off)
                .compile(&[plan]),
            Err(ScheduleError::InvalidExpression)
        ));
    }
}

#[test]
fn lookahead_requires_all_mandatory_kinds_before_requesting_children() {
    let plan = lower("match n: list { member: item, has gap }; emit n;");
    let program = super::factory::new(super::concepts::flow_compile::factory::new(&[], Off), Off)
        .compile(&[plan])
        .expect("compile");
    let matcher = anchor_match::factory::new(
        anchor_match::concepts::guards::factory::new(Off),
        anchor_match::concepts::transitions::factory::new(Off),
        Off,
    );
    let coordinates = FileCoordinates::from(NameText::from("sample"));
    let mut sink = matcher.open(&program, b"".as_slice().into(), &coordinates);
    assert!(sink.wants_children(1_u16.into()));
    assert!(!sink.wants_children(2_u16.into()));
    let node = |id, kind, field, ordinal| SyntaxNode {
        id,
        kind,
        field,
        start: 0,
        ordinal,
        trivia: false,
        significant: ordinal,
        tag: 0,
    };
    assert!(sink.begin_node(1_u16.into(), ChildKinds(1 << 2)));
    sink.enter(node(0, 1, 0, 0));
    assert!(!sink.begin_node(2_u16.into(), ChildKinds(0)));
    sink.leave(0);
    sink.leave(0);

    assert!(sink.begin_node(1_u16.into(), ChildKinds((1 << 2) | (1 << 4))));
    sink.enter(node(2, 1, 0, 0));
    assert!(sink.begin_node(2_u16.into(), ChildKinds(0)));
    sink.enter(node(3, 2, 1, 0));
    sink.leave(0);
    assert!(sink.begin_node(4_u16.into(), ChildKinds(0)));
    sink.enter(node(4, 4, 0, 1));
    sink.leave(0);
    sink.leave(0);
    assert_eq!(sink.requests(&mut Vec::new()), Ok(CommentDemand::Dormant));
    let hits = sink.finish().expect("balanced");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].bindings[0].id, 2);
}

#[test]
fn unavailable_binding_read_is_rejected_at_pack_compile_time() {
    let plan = lower("match n: token word where n.binding_reads = 1; emit n;");
    let compiler = super::factory::new(super::concepts::flow_compile::factory::new(&[], Off), Off);
    assert!(matches!(
        compiler.compile(&[plan]),
        Err(ScheduleError::UnsupportedProperty(
            SyntaxProperty::BindingReads
        ))
    ));
}
