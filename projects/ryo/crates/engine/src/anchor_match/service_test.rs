//! Trace one grammar through the structural compiler and projected output.
use super::interface::{AnchorMatchServicePort as _, AnchorSinkServicePort};
use crate::anchor_match::schema::FileCoordinates;
use crate::pack_compile::{self, interface::PackCompileServicePort as _, service_test};
use instrumentation::Off;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::CommentDemand;
use ryo_language::walk::concepts::syntax_visit::schema::SiblingSignificance;
use ryo_language::walk::concepts::syntax_visit::{
    interface::SyntaxVisitServicePort as _,
    schema::{ChildKinds, SyntaxNode, VisitDecision},
};
use ryo_language::{GrammarClosure, NameText, SyntaxProperty, TokenDemand};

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
    let coordinates = FileCoordinates::from((NameText::from("sample"), b"".as_slice()));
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
        significance: SiblingSignificance::Significant,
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
    let coordinates = FileCoordinates::from((NameText::from("sample"), b"".as_slice()));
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
    let coordinates = FileCoordinates::from((NameText::from("sample"), b"".as_slice()));
    let mut sink = matcher.open(&program, b"x".as_slice().into(), &coordinates);
    sink.enter(SyntaxNode {
        id: 0,
        kind: 2,
        field: 0,
        start: 0,
        ordinal: 0,
        significance: SiblingSignificance::Significant,
        significant: 0,
        tag: 0,
    });
    sink.leave(1);
    assert!(matches!(sink.finish(), Err(WalkError::Library)));
}

#[test]
fn counts_all_prior_siblings_per_state() {
    let plans = ["= 1", "= 2", "> 1", "= 0"].map(|test| {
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
    let coordinates = FileCoordinates::from((NameText::from("sample"), b"".as_slice()));
    let mut sink = matcher.open(&program, b"".as_slice().into(), &coordinates);
    let node = |id, kind| SyntaxNode {
        id,
        kind,
        field: 1,
        start: 0,
        ordinal: id,
        significance: SiblingSignificance::Significant,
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
    assert_eq!(hits, [(1, 3), (3, 0), (5, 1), (5, 2), (7, 2)]);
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
    let coordinates = FileCoordinates::from((NameText::from("sample"), b"".as_slice()));
    let mut sink = matcher.open(&program, b"  x12a34".as_slice().into(), &coordinates);
    sink.enter(SyntaxNode {
        id: 0,
        kind: 5,
        field: 0,
        ordinal: 0,
        significance: SiblingSignificance::Significant,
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
    let coordinates = FileCoordinates::from((NameText::from("sample"), b"".as_slice()));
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
            significance: SiblingSignificance::Significant,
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
    let coordinates = FileCoordinates::from((NameText::from("sample"), b"".as_slice()));
    let mut sink = matcher.open(&program, b"".as_slice().into(), &coordinates);
    let node = |id, kind| SyntaxNode {
        id,
        kind,
        field: 0,
        ordinal: id,
        significance: SiblingSignificance::Significant,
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
    let coordinates = FileCoordinates::from((NameText::from("sample"), b"".as_slice()));
    let mut sink = matcher.open(&program, b"".as_slice().into(), &coordinates);
    let node = |id, kind| SyntaxNode {
        id,
        kind,
        field: 0,
        ordinal: id,
        significance: SiblingSignificance::Significant,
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
    let coordinates = FileCoordinates::from((NameText::from("sample"), b"".as_slice()));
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
            significance: if trivia {
                SiblingSignificance::Trivia
            } else {
                SiblingSignificance::Significant
            },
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
            let coordinates = FileCoordinates::from((NameText::from("sample"), b"".as_slice()));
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
                significance: SiblingSignificance::Significant,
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
    let coordinates = FileCoordinates::from((NameText::from("sample"), b"".as_slice()));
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
                significance: SiblingSignificance::Significant,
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

#[test]
fn visiting_a_comment_activates_the_next_punctuator() {
    let plan = service_test::lower("match c: token block { next token punctuator }; emit c;");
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
    let source = b"f(/*c*/)".as_slice();
    let coordinates = FileCoordinates::from((NameText::from("sample"), source));
    let mut sink = matcher.open(&program, source.into(), &coordinates);
    let node = |id, kind, start, ordinal, significant, trivia| SyntaxNode {
        id,
        kind,
        field: 0,
        start,
        ordinal,
        significant,
        significance: if trivia {
            SiblingSignificance::Trivia
        } else {
            SiblingSignificance::Significant
        },
        tag: 0,
    };
    let block = 7_u16;
    let punctuator = 8_u16;
    sink.enter(node(0, 1, 0, 0, 0, false));
    assert_eq!(sink.token_kinds(), ChildKinds(1 << block));
    sink.visit_leaf(node(3, block.into(), 2, 2, 2, true), 7);
    assert_ne!(sink.token_kinds().0 & (1 << punctuator), 0);
    assert_eq!(
        sink.token_demand(punctuator.into(), 7, 8),
        TokenDemand::WithTokens
    );
    sink.visit_leaf(node(4, punctuator.into(), 7, 3, 2, false), 8);
    sink.leave(8);
    assert_eq!(sink.requests(&mut Vec::new()), Ok(CommentDemand::Dormant));
    let hits = sink.finish().expect("complete");
    assert_eq!(hits.len(), 1);
    let comment = &hits[0].bindings[0];
    assert_eq!((comment.start, comment.end), (2, 7));
}

#[test]
fn scoped_token_kinds_restore_the_parent_and_check_spelling_collisions() {
    let plans = [
        r#"match x: list { has y: token plus where y.text = "?." }; emit y;"#,
        "match x: item { contains y: token word }; emit y;",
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
    let coordinates = FileCoordinates::from((NameText::from("sample"), b"".as_slice()));
    let mut sink = matcher.open(&program, b",???.".as_slice().into(), &coordinates);
    let node = |id, kind, start| SyntaxNode {
        id,
        kind,
        field: 0,
        start,
        ordinal: id,
        significant: id,
        significance: SiblingSignificance::Significant,
        tag: 0,
    };
    assert_eq!(sink.token_kinds(), ChildKinds(0));
    sink.enter(node(0, 1, 0));
    assert_eq!(sink.token_kinds(), ChildKinds(1 << 6));
    assert_eq!(
        sink.token_demand(6_u16.into(), 0, 1),
        TokenDemand::NodesOnly
    );
    sink.enter(node(1, 2, 1));
    assert_eq!(sink.token_kinds(), ChildKinds(1 << 5));
    sink.leave(1);
    assert_eq!(sink.token_kinds(), ChildKinds(1 << 6));
    for (id, start) in [(2, 1), (3, 3)] {
        assert_eq!(
            sink.token_demand(6_u16.into(), start, start + 2),
            TokenDemand::WithTokens
        );
        sink.visit_leaf(node(id, 6, start), start + 2);
    }
    sink.leave(5);
    assert_eq!(sink.token_kinds(), ChildKinds(0));
    assert_eq!(sink.requests(&mut Vec::new()), Ok(CommentDemand::Dormant));
    let hits = sink.finish().expect("complete");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].bindings[0].start, 3);
}

#[test]
fn binding_equality_requests_only_compatible_names_and_preserves_escapes() {
    let plan = service_test::lower(
        "match x: list { has y: item } where x.binding_id = y.binding_id; emit x;",
    );
    let compiler = pack_compile::factory::new(
        pack_compile::concepts::flow_compile::factory::new(&[SyntaxProperty::BindingId], Off),
        Off,
    );
    let program = compiler.compile(&[], &[plan]).expect("binding comparison");
    let matcher = super::factory::new(
        super::concepts::guards::factory::new(Off),
        super::concepts::transitions::factory::new(Off),
        Off,
    );
    let coordinates = FileCoordinates::from((NameText::from("sample"), b"abc".as_slice()));
    let node = |id, kind, start| SyntaxNode {
        id,
        kind,
        field: 0,
        start,
        ordinal: 0,
        significant: 0,
        significance: SiblingSignificance::Significant,
        tag: 0,
    };
    for (source, expected) in [("ab:ac", 0), ("ab:ab", 1), ("ab:a\\u0062", 1)] {
        let end = u32::try_from(source.len()).expect("short input");
        let mut sink = matcher.open(&program, source.as_bytes().into(), &coordinates);
        sink.enter(node(0, 1, 0));
        sink.visit_leaf(node(1, 2, 3), end);
        sink.leave(end);
        let mut requests = Vec::new();
        assert_eq!(sink.requests(&mut requests), Ok(CommentDemand::Dormant));
        assert_eq!(requests.len(), expected * 2, "{source}");
        assert_eq!(sink.finish().expect("complete").len(), expected, "{source}");
    }
}

#[test]
fn only_complete_anchored_alternatives_restrict_token_spelling() {
    let matcher = super::factory::new(
        super::concepts::guards::factory::new(Off),
        super::concepts::transitions::factory::new(Off),
        Off,
    );
    let compiler = pack_compile::factory::new(
        pack_compile::concepts::flow_compile::factory::new(&[], Off),
        Off,
    );
    let coordinates = FileCoordinates::from((NameText::from("sample"), b"".as_slice()));
    for (pattern, demand, matches) in [
        ("^(abc|xyz)$", TokenDemand::NodesOnly, 1),
        ("^abc", TokenDemand::WithTokens, 2),
        ("abc$", TokenDemand::WithTokens, 1),
        ("^(abc|a.*)$", TokenDemand::WithTokens, 2),
    ] {
        let plan = service_test::lower(&format!(
            r#"match list {{ has n: token word where n.matches = "{pattern}" }}; emit n;"#
        ));
        let program = compiler.compile(&[], &[plan]).expect("lexical predicate");
        let mut sink = matcher.open(&program, b"abcabcde".as_slice().into(), &coordinates);
        let node = |id, kind, start| SyntaxNode {
            id,
            kind,
            field: 0,
            start,
            ordinal: id,
            significant: id,
            significance: SiblingSignificance::Significant,
            tag: 0,
        };
        sink.enter(node(0, 1, 0));
        assert_eq!(
            sink.token_demand(5_u16.into(), 0, 3),
            TokenDemand::WithTokens
        );
        sink.visit_leaf(node(1, 5, 0), 3);
        let actual = sink.token_demand(5_u16.into(), 3, 8);
        assert_eq!(actual, demand, "{pattern}");
        if actual == TokenDemand::WithTokens {
            sink.visit_leaf(node(2, 5, 3), 8);
        }
        sink.leave(8);
        assert_eq!(sink.requests(&mut Vec::new()), Ok(CommentDemand::Dormant));
        assert_eq!(sink.finish().expect("complete").len(), matches, "{pattern}");
    }
}
