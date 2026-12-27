//! Wave C (parts 1-3) tests: line spatial containment, gap boundaries, and tuple const lookup tables.

use super::harness::{
    FixtureNode, FixtureProvider, make_leaf_node, make_node, run_fixture_plans, span,
};
use ryo_language::walk::concepts::syntax_tree::schema::{AnnotationKind, NodeFacts, OperatorTag};
use ryo_language::{FieldCode, KindBits, SyntaxAcceptance, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, EmissionPolicy, LineSpatialFilter, MatchClause,
    MatchCondition, MatchElement, MatchExtent, MatchPlan, MatchProperty, MatchValue, Navigation,
    Seal, StructuralEdge, StructuralMatch, StructuralTest,
};
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;
use std::cell::Cell;

fn wave_c1_provider() -> FixtureProvider {
    FixtureProvider {
        nodes: vec![
            make_node(1, 0, 0, 32, vec![1, 2]),
            make_node(10, 0, 9, 17, Vec::new()),
            make_node(11, 0, 18, 26, Vec::new()),
        ],
        tokens: Vec::new(),
        comments: Vec::new(),
        annotation_kind: AnnotationKind::Absent,
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
    }
}

#[test]
fn wave_c1_line_spatial_containment_and_prev_next_navigation() {
    let src = b"prose   \ncode    \ncell    \n\n\nEND";
    let provider = wave_c1_provider();
    let line_clause = |line_spatial: LineSpatialFilter,
                       tests: Vec<StructuralTest>,
                       edges: Vec<StructuralEdge>| MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                element: MatchElement::Line,
                kinds: Vec::new(),
                line_spatial,
                tests,
                edges,
                capture: CaptureMode::Project,
            },
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };
    let rule_out = line_clause(
        LineSpatialFilter::Outside(vec![KindBits(10)]),
        vec![StructuralTest::Matches(WordText::from(" +$"))],
        Vec::new(),
    );
    let rule_in = line_clause(
        LineSpatialFilter::Inside(vec![KindBits(11)]),
        vec![StructuralTest::Matches(WordText::from("cell"))],
        Vec::new(),
    );
    let rule_prev = line_clause(
        LineSpatialFilter::Any,
        vec![StructuralTest::Source(WordText::from(""))],
        vec![StructuralEdge {
            navigation: Navigation::Prev,
            through: EdgePath::Direct,
            seal: Seal::Exists,
            key: EdgeKey::Unkeyed,
            target: StructuralMatch {
                element: MatchElement::Line,
                kinds: Vec::new(),
                line_spatial: LineSpatialFilter::Any,
                tests: vec![StructuralTest::Source(WordText::from(""))],
                edges: Vec::new(),
                capture: CaptureMode::Local,
            },
        }],
    );
    let rule_next = line_clause(
        LineSpatialFilter::Any,
        Vec::new(),
        vec![StructuralEdge {
            navigation: Navigation::Next,
            through: EdgePath::Direct,
            seal: Seal::Exists,
            key: EdgeKey::Unkeyed,
            target: StructuralMatch {
                element: MatchElement::Line,
                kinds: Vec::new(),
                line_spatial: LineSpatialFilter::Any,
                tests: vec![StructuralTest::Source(WordText::from("END"))],
                edges: Vec::new(),
                capture: CaptureMode::Local,
            },
        }],
    );
    let hits = run_fixture_plans(
        &provider,
        &[],
        &[rule_out, rule_in, rule_prev, rule_next],
        "a.txt",
        src,
    )
    .expect("execute wave c1");
    let got: Vec<(usize, u32, u32)> = hits
        .iter()
        .map(|hit| (hit.rule.0, hit.start.0, hit.end.0))
        .collect();
    assert_eq!(
        got,
        vec![
            (0, 0, 8),
            (0, 18, 26),
            (1, 18, 26),
            (2, 28, 28),
            (3, 28, 28),
        ]
    );
}

#[test]
fn wave_c2_leading_and_trailing_gap_boundaries() {
    let src = b"a  \n  foo\t\nb  bar c";
    let provider = FixtureProvider {
        nodes: vec![
            make_node(1, 0, 0, 19, vec![1, 2]),
            make_node(2, 0, 6, 9, Vec::new()),
            make_node(2, 0, 14, 17, Vec::new()),
        ],
        tokens: Vec::new(),
        comments: Vec::new(),
        annotation_kind: AnnotationKind::Absent,
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
    };
    let rule = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                line_spatial: LineSpatialFilter::Any,
                tests: Vec::new(),
                edges: Vec::new(),
                capture: CaptureMode::Project,
            },
            conditions: vec![
                MatchCondition {
                    left: MatchValue::CharLen(Box::new(MatchValue::LeadingGap(Count(0)))),
                    comparison: Comparison::Equal,
                    right: MatchValue::Number(5_i64.into()),
                },
                MatchCondition {
                    left: MatchValue::CountMatches(
                        Box::new(MatchValue::LeadingGap(Count(0))),
                        WordText::from("\n"),
                    ),
                    comparison: Comparison::Equal,
                    right: MatchValue::Number(1_i64.into()),
                },
                MatchCondition {
                    left: MatchValue::TrailingGap(Count(0)),
                    comparison: Comparison::StartsWith,
                    right: MatchValue::Bytes(WordText::from("\t")),
                },
            ],
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };
    let hits = run_fixture_plans(&provider, &[], &[rule], "a.txt", src).expect("execute wave c2");
    assert_eq!(hits.len(), 1);
    assert_eq!((hits[0].start.0, hits[0].end.0), (6, 9));
}

#[test]
fn wave_c3_tuple_const_lookup_tables() {
    let src = b"<IMG align=left><DIV class=x>";
    let provider = FixtureProvider {
        nodes: vec![
            make_node(1, 0, 0, 29, vec![1, 3]),
            FixtureNode {
                facts: NodeFacts {
                    kind: KindBits(2),
                    field: FieldCode(0),
                    tag: OperatorTag::Absent,
                    span: span(0, 16),
                },
                children: vec![2],
                fact_name: Some("IMG".to_owned()),
                fact_number: None,
            },
            make_leaf_node(3, 0, 5, 15, "align"),
            FixtureNode {
                facts: NodeFacts {
                    kind: KindBits(2),
                    field: FieldCode(0),
                    tag: OperatorTag::Absent,
                    span: span(16, 29),
                },
                children: vec![4],
                fact_name: Some("DIV".to_owned()),
                fact_number: None,
            },
            make_leaf_node(3, 0, 21, 28, "class"),
        ],
        tokens: Vec::new(),
        comments: Vec::new(),
        annotation_kind: AnnotationKind::Absent,
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
    };
    let table = vec![
        vec![WordText::from("img"), WordText::from("align")],
        vec![WordText::from("td"), WordText::from("width")],
    ];
    let make_rule = |comparison: Comparison| MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                line_spatial: LineSpatialFilter::Any,
                tests: Vec::new(),
                edges: vec![StructuralEdge {
                    navigation: Navigation::Child,
                    through: EdgePath::Direct,
                    seal: Seal::Exists,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
                        element: MatchElement::Node,
                        kinds: vec![KindBits(3)],
                        line_spatial: LineSpatialFilter::Any,
                        tests: Vec::new(),
                        edges: Vec::new(),
                        capture: CaptureMode::Operand(Count(1)),
                    },
                }],
                capture: CaptureMode::Project,
            },
            conditions: vec![MatchCondition {
                left: MatchValue::Tuple(vec![
                    MatchValue::Lower(Box::new(MatchValue::Read(
                        Count(0),
                        MatchProperty::Fact(SyntaxProperty::StaticName),
                    ))),
                    MatchValue::Read(Count(1), MatchProperty::Fact(SyntaxProperty::StaticName)),
                ]),
                comparison,
                right: MatchValue::TupleSet(table.clone()),
            }],
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };
    let hits = run_fixture_plans(
        &provider,
        &[],
        &[make_rule(Comparison::In), make_rule(Comparison::NotIn)],
        "a.txt",
        src,
    )
    .expect("execute wave c3");
    let got: Vec<(usize, u32, u32)> = hits
        .iter()
        .map(|hit| (hit.rule.0, hit.start.0, hit.end.0))
        .collect();
    assert_eq!(got, vec![(0, 0, 16), (1, 16, 29)]);
}

#[test]
fn spatial_kind_sets_deduplicate_overlapping_clauses_with_large_span_sets() {
    use super::harness::{QuietKit, RecordingPolicy, make_exec};
    use crate::direct_match::concepts::compiler;
    use crate::direct_match::concepts::compiler::interface::CompilerServicePort as _;
    use crate::direct_match::interface::DirectMatchServicePort as _;
    use crate::direct_match::schema::FileContext;
    use ryo_language::author::types::ByteSlice;

    // R3-P0-03: 50 overlapping spatial line clauses sharing 2 distinct kind-sets (`[2]` and `[3]`)
    // deduplicate to exactly 2 `SpatialSetId`s and merge 500 overlapping spans in O(S log S).
    let compiler = compiler::factory::new(QuietKit);
    let mut plans = Vec::with_capacity(50);
    for idx in 0_usize..50_usize {
        let kind = if idx % 2 == 0 {
            KindBits(2)
        } else {
            KindBits(3)
        };
        let filter = if idx % 2 == 0 {
            LineSpatialFilter::Inside(vec![kind])
        } else {
            LineSpatialFilter::Outside(vec![kind])
        };
        plans.push(MatchPlan {
            first: MatchClause {
                root: StructuralMatch {
                    element: MatchElement::Line,
                    kinds: Vec::new(),
                    line_spatial: filter,
                    tests: vec![StructuralTest::Matches(WordText::from("MARK"))],
                    edges: Vec::new(),
                    capture: CaptureMode::Project,
                },
                conditions: Vec::new(),
                or_groups: Vec::new(),
                extent: MatchExtent::Single,
                suppression: EmissionPolicy::Unconditional,
            },
            alternatives: Vec::new(),
        });
    }
    let prog = compiler
        .compile_with_capabilities(&[], super::harness::test_caps(), &plans)
        .expect("compile 50 spatial clauses");
    assert_eq!(
        prog.body.spatial_sets.len(),
        2,
        "equivalent spatial kind-sets must deduplicate to 2 SpatialSetIds"
    );

    // Build 100 lines: lines 0..50 are inside kind 2; lines 50..100 are inside kind 3.
    // Every 10th line contains "MARK" (5 inside kind 2, 5 inside kind 3).
    let mut src = Vec::new();
    let mut line_starts = Vec::with_capacity(100);
    let mut line_ends = Vec::with_capacity(100);
    for line_idx in 0_usize..100_usize {
        let start = u32::try_from(src.len()).unwrap_or(0);
        if line_idx % 10 == 0 {
            src.extend_from_slice(b"MARK_LINE");
        } else {
            src.extend_from_slice(b"plain");
        }
        let end = u32::try_from(src.len()).unwrap_or(0);
        src.push(b'\n');
        line_starts.push(start);
        line_ends.push(end);
    }
    let total_len = u32::try_from(src.len()).unwrap_or(0);
    let mut nodes = vec![make_node(1, 0, 0, total_len, Vec::new())];
    let mut root_children = Vec::with_capacity(500);
    // 250 overlapping kind-2 spans covering lines 0..50, and 250 overlapping kind-3 spans covering lines 50..100.
    for rep in 0_usize..250_usize {
        let lo = rep % 50;
        let hi = 49;
        let id = nodes.len();
        root_children.push(id);
        nodes.push(make_node(2, 0, line_starts[lo], line_ends[hi], Vec::new()));
    }
    for rep in 0_usize..250_usize {
        let lo = 50 + (rep % 50);
        let hi = 99;
        let id = nodes.len();
        root_children.push(id);
        nodes.push(make_node(3, 0, line_starts[lo], line_ends[hi], Vec::new()));
    }
    nodes[0].children = root_children;

    let provider = FixtureProvider {
        nodes,
        tokens: Vec::new(),
        comments: Vec::new(),
        annotation_kind: AnnotationKind::Absent,
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
    };
    let policy = RecordingPolicy::default();
    let mut exec = make_exec(&provider, &policy);
    let hits = exec
        .execute(
            &prog,
            FileContext::from("spatial.txt"),
            ByteSlice::from(&*src),
        )
        .expect("execute 50 overlapping spatial clauses");
    // Each of the 25 Inside(kind 2) rules hits the 5 MARK lines in 0..50 (125 hits),
    // and each of the 25 Outside(kind 3) rules ALSO hits the 5 MARK lines in 0..50 (125 hits) -> 250 hits.
    assert_eq!(hits.len(), 250);
}

#[test]
fn fifty_distinct_overlapping_spatial_sets_sharing_common_kind_avoid_span_copying() {
    use super::harness::{QuietKit, RecordingPolicy, make_exec};
    use crate::direct_match::concepts::compiler;
    use crate::direct_match::concepts::compiler::interface::CompilerServicePort as _;
    use crate::direct_match::interface::DirectMatchServicePort as _;
    use crate::direct_match::schema::FileContext;
    use ryo_language::author::types::ByteSlice;

    // R3-P0-03: 50 DISTINCT spatial kind-sets `[10, 100 + i]` all sharing common kind `10`.
    // Spans are partitioned and merged ONCE per KindBits (O(S) total, never copying S spans 50 times).
    let compiler = compiler::factory::new(QuietKit);
    let mut plans = Vec::with_capacity(50);
    for idx in 0_usize..50_usize {
        let extra_kind = KindBits(u16::try_from(100 + idx).unwrap_or(100));
        let filter = if idx % 2 == 0 {
            LineSpatialFilter::Outside(vec![KindBits(10), extra_kind])
        } else {
            LineSpatialFilter::Inside(vec![KindBits(10), extra_kind])
        };
        plans.push(MatchPlan {
            first: MatchClause {
                root: StructuralMatch {
                    element: MatchElement::Line,
                    kinds: Vec::new(),
                    line_spatial: filter,
                    tests: vec![StructuralTest::Matches(WordText::from("TARGET"))],
                    edges: Vec::new(),
                    capture: CaptureMode::Project,
                },
                conditions: Vec::new(),
                or_groups: Vec::new(),
                extent: MatchExtent::Single,
                suppression: EmissionPolicy::Unconditional,
            },
            alternatives: Vec::new(),
        });
    }
    let prog = compiler
        .compile_with_capabilities(&[], super::harness::test_caps(), &plans)
        .expect("compile 50 distinct overlapping spatial sets");
    assert_eq!(
        prog.body.spatial_sets.len(),
        50,
        "all 50 distinct kind-sets must be represented"
    );

    // Line 0 (0..6): "TARGET" covered by shared kind 10.
    // Line 1 (7..13): "TARGET" covered by abutting kind 10 (7..10) + kind 101 (10..13) for rule 1.
    // Line 2 (14..20): "TARGET" uncovered by any spatial kind.
    let src = b"TARGET\nTARGET\nTARGET\n";
    let mut nodes = vec![make_node(1, 0, 0, 21, Vec::new())];
    let mut children = Vec::new();
    for _ in 0_usize..200_usize {
        let id = nodes.len();
        children.push(id);
        nodes.push(make_node(10, 0, 0, 6, Vec::new()));
    }
    // Adjacent abutment on line 1: kind 10 covers [7, 10), kind 101 covers [10, 13).
    let half_a = nodes.len();
    children.push(half_a);
    nodes.push(make_node(10, 0, 7, 10, Vec::new()));
    let half_b = nodes.len();
    children.push(half_b);
    nodes.push(make_node(101, 0, 10, 13, Vec::new()));
    nodes[0].children = children;

    let provider = FixtureProvider {
        nodes,
        tokens: Vec::new(),
        comments: Vec::new(),
        annotation_kind: AnnotationKind::Absent,
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
    };
    let policy = RecordingPolicy::default();
    let mut exec = make_exec(&provider, &policy);
    let hits = exec
        .execute(
            &prog,
            FileContext::from("overlap.txt"),
            ByteSlice::from(&src[..]),
        )
        .expect("execute 50 distinct overlapping spatial sets");

    // 25 even Outside([10, 100+i]) rules match ONLY line 2 (14..20) -> 25 hits (line 0 and line 1 overlap kind 10).
    // 25 odd Inside([10, 100+i]) rules match line 0 (0..6) -> 25 hits;
    // rule 1 (Inside([10, 101])) ALSO matches line 1 (7..13) via abutting kind 10 + kind 101 -> +1 hit.
    assert_eq!(hits.len(), 51);
    let rule1_spans: Vec<(u32, u32)> = hits
        .iter()
        .filter(|hit| hit.rule.0 == 1)
        .map(|hit| (hit.start.0, hit.end.0))
        .collect();
    assert_eq!(rule1_spans, vec![(0, 6), (7, 13)]);
}
