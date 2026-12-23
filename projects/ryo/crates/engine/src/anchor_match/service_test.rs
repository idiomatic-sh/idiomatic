//! Trace one grammar through the structural compiler and projected output.
use super::interface::{AnchorMatchServicePort as _, AnchorSinkServicePort};
use crate::anchor_match::schema::FileCoordinates;
use crate::pack_compile::{self, interface::PackCompileServicePort as _, service_test};
use instrumentation::Off;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::CommentDemand;
use ryo_language::walk::concepts::syntax_visit::{
    interface::SyntaxVisitServicePort as _,
    schema::{ChildKinds, SyntaxNode, VisitDecision},
};
use ryo_language::{GrammarClosure, NameText};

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
        "match x: item {count(after item) = 1}; emit x;",
        "match x: root {count(contains item) = 2}; emit x;",
        "match x: item {not exists contains item}; emit x;",
        "match x: list {last member: y: item} where y.field_index = 1; emit y;",
    ].map(service_test::lower);
    let program = pack_compile::factory::new(
        pack_compile::concepts::flow_compile::factory::new(&[], Off),
        Off,
    )
    .compile(&[], &plans)
    .expect("compile");
    let matcher = super::factory::new(
        super::concepts::guards::factory::new(Off),
        super::concepts::transitions::factory::new(Off),
        Off,
    );
    let coordinates = FileCoordinates::from(NameText::from("sample"));
    let sink = matcher.open(&program, b"a\nb".as_slice().into(), &coordinates);
    check(sink);
}
fn check(mut sink: impl AnchorSinkServicePort) {
    let node = |id, kind, field, start, tag| SyntaxNode {
        id,
        kind,
        field,
        start,
        ordinal: 0,
        trivia: false,
        significant: 0,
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
    assert_eq!(sink.requests(&mut Vec::new()), Ok(CommentDemand::Dormant));
    let mut actual: Vec<_> = sink
        .finish()
        .expect("balanced")
        .iter()
        .map(|hit| {
            (
                hit.rule,
                hit.bindings[0].id,
                hit.bindings[0].start,
                hit.bindings[0].end,
            )
        })
        .collect();
    actual.sort_unstable();
    assert_eq!(
        actual,
        [
            (0, 3, 0, 1),
            (1, 4, 2, 3),
            (2, 4, 2, 3),
            (3, 4, 2, 3),
            (5, 2, 0, 3),
            (7, 4, 2, 3),
            (8, 0, 0, 3),
            (9, 3, 0, 1),
            (9, 4, 2, 3),
            (10, 4, 2, 3)
        ]
    );
}

#[test]
fn refuses_unbalanced_stream() {
    let program = pack_compile::factory::new(
        pack_compile::concepts::flow_compile::factory::new(&[], Off),
        Off,
    )
    .compile(&[], &[])
    .expect("empty");
    let matcher = super::factory::new(
        super::concepts::guards::factory::new(Off),
        super::concepts::transitions::factory::new(Off),
        Off,
    );
    let coordinates = FileCoordinates::from(NameText::from("sample"));
    let mut sink = matcher.open(&program, b"".as_slice().into(), &coordinates);
    sink.leave(0);
    assert!(matches!(
        sink.requests(&mut Vec::new()),
        Err(WalkError::Library)
    ));
    assert!(matches!(sink.finish(), Err(WalkError::Library)));
}

#[test]
fn refuses_to_publish_unfiltered_hits_without_requests() {
    let plan = service_test::lower(r#"match n: item where n.file = "other"; emit n;"#);
    let program = pack_compile::factory::new(
        pack_compile::concepts::flow_compile::factory::new(&[], Off),
        Off,
    )
    .compile(&[], &[plan])
    .expect("compile");
    let matcher = super::factory::new(
        super::concepts::guards::factory::new(Off),
        super::concepts::transitions::factory::new(Off),
        Off,
    );
    let coordinates = FileCoordinates::from(NameText::from("sample"));
    let mut sink = matcher.open(&program, b"x".as_slice().into(), &coordinates);
    sink.enter(SyntaxNode {
        id: 0,
        kind: 2,
        field: 0,
        start: 0,
        ordinal: 0,
        trivia: false,
        significant: 0,
        tag: 0,
    });
    sink.leave(1);
    assert!(matches!(sink.finish(), Err(WalkError::Library)));
}

#[test]
fn counts_all_prior_siblings_per_state() {
    let plans = ["= 1", "= 2", "> 1"].map(|test| {
        service_test::lower(&format!(
            "match y: gap {{count(after item) {test}}}; emit y;"
        ))
    });
    let program = pack_compile::factory::new(
        pack_compile::concepts::flow_compile::factory::new(&[], Off),
        Off,
    )
    .compile(&[], &plans)
    .expect("compile");
    let matcher = super::factory::new(
        super::concepts::guards::factory::new(Off),
        super::concepts::transitions::factory::new(Off),
        Off,
    );
    let coordinates = FileCoordinates::from(NameText::from("sample"));
    let mut sink = matcher.open(&program, b"".as_slice().into(), &coordinates);
    let node = |id, kind| SyntaxNode {
        id,
        kind,
        field: 1,
        start: 0,
        ordinal: id,
        trivia: false,
        significant: id,
        tag: 0,
    };
    sink.enter(node(0, 1));
    for id in 1..=7 {
        sink.enter(node(id, if id % 2 == 0 { 2 } else { 4 }));
        sink.leave(0);
    }
    sink.leave(0);
    assert_eq!(sink.requests(&mut Vec::new()), Ok(CommentDemand::Dormant));
    let hits: Vec<_> = sink
        .finish()
        .expect("balanced")
        .iter()
        .map(|hit| (hit.bindings[0].id, hit.rule))
        .collect();
    assert_eq!(hits, [(3, 0), (5, 1), (5, 2), (7, 2)]);
}

#[test]
fn byte_predicates_and_each_captured_span_use_original_offsets() {
    let plans = [
        r#"match n: token word where n.matches = "^x" and n.capture = "([0-9]+)"; emit n;"#,
        r#"match n: token word where n.excludes = "[0-9]"; emit n;"#,
    ]
    .map(service_test::lower);
    let program = pack_compile::factory::new(
        pack_compile::concepts::flow_compile::factory::new(&[], Off),
        Off,
    )
    .compile(&[], &plans)
    .expect("compile");
    let matcher = super::factory::new(
        super::concepts::guards::factory::new(Off),
        super::concepts::transitions::factory::new(Off),
        Off,
    );
    let coordinates = FileCoordinates::from(NameText::from("sample"));
    let mut sink = matcher.open(&program, b"  x12a34".as_slice().into(), &coordinates);
    sink.enter(SyntaxNode {
        id: 0,
        kind: 5,
        field: 0,
        ordinal: 0,
        trivia: false,
        significant: 0,
        start: 2,
        tag: 0,
    });
    sink.leave(8);
    assert_eq!(sink.requests(&mut Vec::new()), Ok(CommentDemand::Dormant));
    let hits: Vec<_> = sink
        .finish()
        .expect("balanced")
        .iter()
        .map(|hit| (hit.rule, hit.bindings[0].start, hit.bindings[0].end))
        .collect();
    assert_eq!(hits, [(0, 3, 5), (0, 6, 8)]);
}

#[test]
fn wildcard_paths_stop_at_the_first_broken_wrapper() {
    let plans = [
        "step peel = wrap.inner; match root {member: through(peel)* x: _}; emit x;",
        "match root {contains x: item}; emit x;",
    ]
    .map(service_test::lower);
    let program = pack_compile::factory::new(
        pack_compile::concepts::flow_compile::factory::new(&[], Off),
        Off,
    )
    .compile(&[], &plans)
    .expect("paths");
    let matcher = super::factory::new(
        super::concepts::guards::factory::new(Off),
        super::concepts::transitions::factory::new(Off),
        Off,
    );
    let coordinates = FileCoordinates::from(NameText::from("sample"));
    let mut sink = matcher.open(&program, b"".as_slice().into(), &coordinates);
    for (id, kind, field) in [
        (0, 0, 0),
        (1, 3, 1),
        (2, 3, 2),
        (3, 1, 2),
        (4, 3, 2),
        (5, 2, 2),
    ] {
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
    for _ in 0_u32..6 {
        sink.leave(0);
    }
    assert_eq!(sink.requests(&mut Vec::new()), Ok(CommentDemand::Dormant));
    let mut hits: Vec<_> = sink
        .finish()
        .expect("balanced")
        .into_iter()
        .map(|hit| (hit.rule, hit.bindings[0].id))
        .collect();
    hits.sort_unstable();
    assert_eq!(hits, [(0, 1), (0, 2), (0, 3), (1, 5)]);
}

#[test]
fn skipped_scopes_preserve_sibling_boundaries_and_descendant_subscriptions() {
    let plans = [
        "match root {contains x: item}; emit x;",
        "match root {has x: item}; emit x;",
        "match x: item {after item}; emit x;",
    ]
    .map(service_test::lower);
    let program = pack_compile::factory::new(
        pack_compile::concepts::flow_compile::factory::new(&[], Off),
        Off,
    )
    .compile(&[], &plans)
    .expect("paths");
    let matcher = super::factory::new(
        super::concepts::guards::factory::new(Off),
        super::concepts::transitions::factory::new(Off),
        Off,
    );
    let coordinates = FileCoordinates::from(NameText::from("sample"));
    let mut sink = matcher.open(&program, b"".as_slice().into(), &coordinates);
    let node = |id, kind| SyntaxNode {
        id,
        kind,
        field: 0,
        ordinal: id,
        trivia: false,
        significant: id,
        start: 0,
        tag: 0,
    };
    sink.enter(node(0, 0));
    sink.enter(node(1, 2));
    sink.leave(0);
    assert_eq!(
        sink.begin_node(3_u16.into(), ChildKinds(1 << 3)),
        VisitDecision::Descend
    );
    assert_eq!(
        sink.begin_node(3_u16.into(), ChildKinds(1 << 2)),
        VisitDecision::Descend
    );
    for id in [4, 5] {
        assert_eq!(
            sink.begin_node(2_u16.into(), ChildKinds(0)),
            VisitDecision::Enter
        );
        sink.enter(node(id, 2));
        sink.leave(0);
    }
    sink.leave(0);
    sink.leave(0);
    sink.leave(0);
    assert_eq!(sink.requests(&mut Vec::new()), Ok(CommentDemand::Dormant));
    let mut hits: Vec<_> = sink
        .finish()
        .expect("balanced")
        .into_iter()
        .map(|hit| (hit.rule, hit.bindings[0].id))
        .collect();
    hits.sort_unstable();
    assert_eq!(hits, [(0, 1), (0, 4), (0, 5), (1, 1), (2, 5)]);
}

#[test]
fn following_sibling_demand_is_local_to_the_direct_parent() {
    let plans = [
        "match x: item {parent list, next gap}; emit x;",
        "match x: item {parent list, before gap}; emit x;",
    ]
    .map(service_test::lower);
    let program = pack_compile::factory::new(
        pack_compile::concepts::flow_compile::factory::new(&[], Off),
        Off,
    )
    .compile(&[], &plans)
    .expect("paths");
    let matcher = super::factory::new(
        super::concepts::guards::factory::new(Off),
        super::concepts::transitions::factory::new(Off),
        Off,
    );
    let coordinates = FileCoordinates::from(NameText::from("sample"));
    let mut sink = matcher.open(&program, b"".as_slice().into(), &coordinates);
    let node = |id, kind| SyntaxNode {
        id,
        kind,
        field: 0,
        ordinal: id,
        trivia: false,
        significant: id,
        start: 0,
        tag: 0,
    };
    sink.enter(node(0, 1));
    sink.enter(node(1, 3));
    for (id, kind) in [(2, 2), (3, 4)] {
        sink.enter(node(id, kind));
        sink.leave(0);
    }
    sink.leave(0);
    for (id, kind) in [(4, 2), (5, 2), (6, 4), (7, 2)] {
        sink.enter(node(id, kind));
        sink.leave(0);
    }
    sink.leave(0);
    assert_eq!(sink.requests(&mut Vec::new()), Ok(CommentDemand::Dormant));
    let mut hits: Vec<_> = sink
        .finish()
        .expect("balanced")
        .into_iter()
        .map(|hit| (hit.rule, hit.bindings[0].id))
        .collect();
    hits.sort_unstable();
    assert_eq!(hits, [(0, 5), (1, 4), (1, 5)]);
}

#[test]
fn prior_ignores_trivia_sharing_a_significant_ordinal() {
    let plans = [
        "match x: item { prior token word }; emit x;",
        "match x: item { prior list }; emit x;",
    ]
    .map(service_test::lower);
    let program = pack_compile::factory::new(
        pack_compile::concepts::flow_compile::factory::new(&[], Off),
        Off,
    )
    .compile(&[], &plans)
    .expect("compile");
    let matcher = super::factory::new(
        super::concepts::guards::factory::new(Off),
        super::concepts::transitions::factory::new(Off),
        Off,
    );
    let coordinates = FileCoordinates::from(NameText::from("sample"));
    let mut sink = matcher.open(&program, b"".as_slice().into(), &coordinates);
    for (id, kind, trivia, significant) in [
        (0, 0, false, 0),
        (1, 5, true, 0),
        (2, 1, false, 0),
        (3, 2, false, 1),
    ] {
        sink.enter(SyntaxNode {
            id,
            kind,
            trivia,
            significant,
            field: 0,
            tag: 0,
            ordinal: id,
            start: 0,
        });
        if id != 0 {
            sink.leave(0);
        }
    }
    sink.leave(0);
    assert_eq!(sink.requests(&mut Vec::new()), Ok(CommentDemand::Dormant));
    let hits = sink.finish().expect("balanced");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].rule, 1);
}

#[test]
fn unwitnessed_frames_validate_source_bounds_with_or_without_lookahead() {
    let plan = service_test::lower("match n: list { member: item }; emit n;");
    let program = pack_compile::factory::new(
        pack_compile::concepts::flow_compile::factory::new(&[], Off),
        Off,
    )
    .compile(&[], &[plan])
    .expect("compile");
    let matcher = super::factory::new(
        super::concepts::guards::factory::new(Off),
        super::concepts::transitions::factory::new(Off),
        Off,
    );
    for available in [ChildKinds(0), ChildKinds(u64::MAX)] {
        for (start, end) in [(1, 0), (0, 2)] {
            let coordinates = FileCoordinates::from(NameText::from("sample"));
            let mut sink = matcher.open(&program, b"x".as_slice().into(), &coordinates);
            assert_eq!(
                sink.begin_node(1_u16.into(), available),
                VisitDecision::Enter
            );
            sink.enter(SyntaxNode {
                id: 0,
                kind: 1,
                field: 0,
                start,
                ordinal: 0,
                trivia: false,
                significant: 0,
                tag: 0,
            });
            sink.leave(end);
            assert!(matches!(
                sink.requests(&mut Vec::new()),
                Err(WalkError::Library)
            ));
            assert!(matches!(sink.finish(), Err(WalkError::Library)));
        }
    }
}

#[test]
fn subtree_demand_follows_admission_and_unknown_grammar_remains_open() {
    let plan = service_test::lower(
        "match n: root {not exists contains root} where n.source = abc; emit n;",
    );
    let grammar = [
        GrammarClosure {
            root: 1,
            children: vec![0],
            descendants: vec![0],
        },
        GrammarClosure {
            root: 2,
            children: vec![64],
            descendants: vec![64],
        },
    ];
    let program = pack_compile::factory::new(
        pack_compile::concepts::flow_compile::factory::new(&[], Off),
        Off,
    )
    .compile(&grammar, &[plan])
    .expect("valid");
    let matcher = super::factory::new(
        super::concepts::guards::factory::new(Off),
        super::concepts::transitions::factory::new(Off),
        Off,
    );
    let coordinates = FileCoordinates::from(NameText::from("sample"));
    let unknown = ChildKinds(u64::MAX);
    for source in [b"abc", b"xyz", b"abc"] {
        let mut sink = matcher.open(&program, source.as_slice().into(), &coordinates);
        assert_eq!(
            sink.begin_node(2_u16.into(), unknown),
            VisitDecision::SkipSubtree
        );
        if source == b"abc" {
            assert_eq!(
                sink.begin_node(3_u16.into(), unknown),
                VisitDecision::Descend
            );
            assert_eq!(
                sink.begin_node(1_u16.into(), unknown),
                VisitDecision::Descend
            );
            assert_eq!(sink.begin_node(0_u16.into(), unknown), VisitDecision::Enter);
            sink.enter(SyntaxNode {
                id: 2,
                kind: 0,
                tag: 0,
                field: 0,
                ordinal: 0,
                significant: 0,
                start: 0,
                trivia: false,
            });
            sink.leave(3);
            sink.leave(3);
            sink.leave(3);
        } else {
            assert_eq!(
                sink.begin_node(1_u16.into(), unknown),
                VisitDecision::SkipSubtree
            );
        }
        assert_eq!(sink.requests(&mut Vec::new()), Ok(CommentDemand::Dormant));
        assert_eq!(
            sink.finish().expect("complete").len(),
            usize::from(source == b"abc")
        );
    }
}
