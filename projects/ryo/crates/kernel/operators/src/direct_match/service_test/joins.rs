//! Equi-join witness ordering, keyed sibling lookups, `through` ancestors, and element-child trie tests.

use super::super::concepts::compiler;
use super::super::concepts::compiler::interface::CompilerServicePort as _;
use super::super::interface::DirectMatchServicePort as _;
use super::super::schema::{FileContext, ScreenMode};
use super::harness::{
    DirectTestError, FixtureNode, FixtureProvider, QuietKit, make_exec, make_leaf_node, make_node,
    span,
};
use ryo_language::author::types::ByteSlice;
use ryo_language::walk::concepts::syntax_tree::schema::{
    NodeFacts, OperatorTag, SyntaxToken, TokenSignificance,
};
use ryo_language::{ByteSpan, FieldCode, KindBits, Offset, SyntaxAcceptance, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, EmissionPolicy, LineSpatialFilter, MatchClause,
    MatchCondition, MatchElement, MatchExtent, MatchPlan, MatchProperty, MatchValue, Navigation,
    Seal, Series, StructuralEdge, StructuralMatch, StructuralTest, Wrapper,
};
use ryo_table::table::types::Count;
use std::cell::Cell;

fn first_seal_join_fixture() -> FixtureProvider {
    let mut nodes = vec![
        FixtureNode {
            facts: NodeFacts {
                kind: KindBits(1),
                field: FieldCode(0),
                tag: OperatorTag::Absent,
                span: ByteSpan {
                    start: Offset(0),
                    end: Offset(16),
                },
            },
            children: vec![1, 2],
            fact_name: None,
            fact_number: None,
        },
        FixtureNode {
            facts: NodeFacts {
                kind: KindBits(2),
                field: FieldCode(1),
                tag: OperatorTag::Absent,
                span: ByteSpan {
                    start: Offset(0),
                    end: Offset(8),
                },
            },
            children: (3..13).collect(),
            fact_name: Some("miss".to_owned()),
            fact_number: None,
        },
        FixtureNode {
            facts: NodeFacts {
                kind: KindBits(2),
                field: FieldCode(1),
                tag: OperatorTag::Absent,
                span: ByteSpan {
                    start: Offset(8),
                    end: Offset(16),
                },
            },
            children: (13..23).collect(),
            fact_name: Some("hit".to_owned()),
            fact_number: None,
        },
    ];
    for idx in 0_u32..10 {
        nodes.push(make_leaf_node(3, 2, idx % 7, (idx % 7) + 1, "other"));
    }
    for idx in 0_u32..10 {
        nodes.push(make_leaf_node(3, 2, 8 + (idx % 7), 9 + (idx % 7), "hit"));
    }
    FixtureProvider {
        nodes,
        tokens: vec![],
        comments: vec![],
        scoped_directives: Vec::new(),
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
        directive_calls: Cell::new(0),
    }
}

#[test]
fn equi_join_preserves_first_seal_structural_witness_selection() -> Result<(), DirectTestError> {
    let source = b"0123456789abcdef";
    let provider = first_seal_join_fixture();
    let plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(1)],
                tests: vec![],
                edges: vec![StructuralEdge {
                    navigation: Navigation::Field(FieldCode(1)),
                    through: EdgePath::Direct,
                    seal: Seal::First,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
                        line_spatial: LineSpatialFilter::Any,
                        element: MatchElement::Node,
                        kinds: vec![KindBits(2)],
                        tests: vec![],
                        edges: vec![StructuralEdge {
                            navigation: Navigation::Field(FieldCode(2)),
                            through: EdgePath::Direct,
                            seal: Seal::Exists,
                            key: EdgeKey::Unkeyed,
                            target: StructuralMatch {
                                line_spatial: LineSpatialFilter::Any,
                                element: MatchElement::Node,
                                kinds: vec![KindBits(3)],
                                tests: vec![],
                                edges: vec![],
                                capture: CaptureMode::Operand(Count(1)),
                            },
                        }],
                        capture: CaptureMode::Project,
                    },
                }],
                capture: CaptureMode::Local,
            },
            extent: MatchExtent::Single,
            conditions: vec![MatchCondition {
                left: MatchValue::Read(Count(0), MatchProperty::Fact(SyntaxProperty::StaticName)),
                comparison: Comparison::Equal,
                right: MatchValue::Read(Count(1), MatchProperty::Fact(SyntaxProperty::StaticName)),
            }],
            or_groups: vec![],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };
    let hits = super::harness::run_fixture_plans(&provider, &[], &[plan], "src/first.ts", source)?;
    assert_eq!(hits.len(), 0);
    Ok(())
}

fn prefix_major_join_fixture() -> FixtureProvider {
    FixtureProvider {
        nodes: vec![
            make_node(1, 0, 0, 10, vec![1, 2, 3, 4, 5, 6]),
            make_leaf_node(2, 1, 0, 1, "k"),
            make_leaf_node(2, 1, 1, 2, "k"),
            make_leaf_node(3, 2, 2, 3, "k"),
            make_leaf_node(3, 2, 4, 5, "k"),
            make_leaf_node(3, 2, 6, 7, "k"),
            make_leaf_node(3, 2, 8, 9, "k"),
        ],
        tokens: vec![],
        comments: vec![],
        scoped_directives: Vec::new(),
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
        directive_calls: Cell::new(0),
    }
}

fn two_field_join_edges() -> Vec<StructuralEdge> {
    vec![
        StructuralEdge {
            navigation: Navigation::Field(FieldCode(1)),
            through: EdgePath::Direct,
            seal: Seal::Exists,
            key: EdgeKey::Unkeyed,
            target: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: vec![],
                edges: vec![],
                capture: CaptureMode::Operand(Count(1)),
            },
        },
        StructuralEdge {
            navigation: Navigation::Field(FieldCode(2)),
            through: EdgePath::Direct,
            seal: Seal::Exists,
            key: EdgeKey::Unkeyed,
            target: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(3)],
                tests: vec![],
                edges: vec![],
                capture: CaptureMode::Operand(Count(2)),
            },
        },
    ]
}

#[test]
fn equi_join_preserves_prefix_major_window_order() -> Result<(), DirectTestError> {
    let source = b"0123456789";
    let provider = prefix_major_join_fixture();
    let window_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(1)],
                tests: vec![],
                edges: two_field_join_edges(),
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: vec![
                MatchCondition {
                    left: MatchValue::Read(
                        Count(1),
                        MatchProperty::Fact(SyntaxProperty::StaticName),
                    ),
                    comparison: Comparison::Equal,
                    right: MatchValue::Read(
                        Count(2),
                        MatchProperty::Fact(SyntaxProperty::StaticName),
                    ),
                },
                MatchCondition {
                    left: MatchValue::Maximum(Series::Difference(
                        Box::new(Series::PriorMax(
                            Box::new(Series::Start(Count(2))),
                            Box::new(Series::Start(Count(0))),
                        )),
                        Box::new(Series::Start(Count(2))),
                    )),
                    comparison: Comparison::Equal,
                    right: MatchValue::Number(6_i64.into()),
                },
            ],
            or_groups: vec![],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };
    let hits =
        super::harness::run_fixture_plans(&provider, &[], &[window_plan], "src/win.ts", source)?;
    assert_eq!(hits.len(), 1);
    assert_eq!((hits[0].start.0, hits[0].end.0), (0, 10));
    Ok(())
}

#[test]
fn equi_join_keeps_facts_dormant_when_structural_edge_rejects() -> Result<(), DirectTestError> {
    let source = b"0123456789";
    let provider = prefix_major_join_fixture();
    let mut edges = two_field_join_edges();
    edges.push(StructuralEdge {
        navigation: Navigation::Child,
        through: EdgePath::Direct,
        seal: Seal::Absent,
        key: EdgeKey::Unkeyed,
        target: StructuralMatch {
            line_spatial: LineSpatialFilter::Any,
            element: MatchElement::Node,
            kinds: vec![KindBits(2)],
            tests: vec![],
            edges: vec![],
            capture: CaptureMode::Local,
        },
    });
    let dormant_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(1)],
                tests: vec![],
                edges,
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: vec![MatchCondition {
                left: MatchValue::Read(Count(1), MatchProperty::Fact(SyntaxProperty::StaticName)),
                comparison: Comparison::Equal,
                right: MatchValue::Read(Count(2), MatchProperty::Fact(SyntaxProperty::StaticName)),
            }],
            or_groups: vec![],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };
    let rejected =
        super::harness::run_fixture_plans(&provider, &[], &[dormant_plan], "src/dorm.ts", source)?;
    assert_eq!(rejected.len(), 0);
    assert_eq!(provider.fact_calls.get(), 0);
    Ok(())
}

fn keyed_last_after_fixture() -> FixtureProvider {
    FixtureProvider {
        nodes: vec![
            make_node(1, 0, 0, 7, vec![1, 2, 3, 4]),
            make_leaf_node(2, 1, 0, 1, "a"),
            make_leaf_node(2, 1, 2, 3, "b"),
            make_leaf_node(2, 1, 4, 5, "a"),
            make_leaf_node(2, 1, 6, 7, "a"),
        ],
        tokens: vec![],
        comments: vec![],
        scoped_directives: Vec::new(),
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
        directive_calls: Cell::new(0),
    }
}

#[test]
fn keyed_last_after_selects_nearest_matching_prior_sibling() -> Result<(), DirectTestError> {
    let source = b"a,b,a,a";
    let provider = keyed_last_after_fixture();
    let plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: vec![],
                edges: vec![StructuralEdge {
                    navigation: Navigation::After,
                    through: EdgePath::Direct,
                    seal: Seal::Last,
                    key: EdgeKey::Equal {
                        sibling: Count(1),
                        owner: Count(0),
                        property: MatchProperty::Text,
                    },
                    target: StructuralMatch {
                        line_spatial: LineSpatialFilter::Any,
                        element: MatchElement::Node,
                        kinds: vec![KindBits(2)],
                        tests: vec![],
                        edges: vec![],
                        capture: CaptureMode::Operand(Count(1)),
                    },
                }],
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Span(Count(1)),
            conditions: vec![],
            or_groups: vec![],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };
    let compiler = compiler::factory::new(QuietKit);
    let program = compiler.compile_with_capabilities(&[], super::harness::test_caps(), &[plan])?;
    let exec = make_exec(&provider);
    let mut scratch = exec.new_scratch();
    let hits = exec
        .execute(
            &mut scratch,
            &program,
            FileContext::from("src/dupe.ts"),
            ByteSlice::from(source.as_slice()),
            ScreenMode::Screened,
        )?
        .hits;
    // Node 3 (4..5) matches nearest prior "a" at 0..1 -> span 0..5.
    // Node 4 (6..7) matches nearest prior "a" at 4..5 (NOT 0..1!) -> span 4..7.
    let spans: Vec<(u32, u32)> = hits.iter().map(|hit| (hit.start.0, hit.end.0)).collect();
    assert_eq!(spans, vec![(0, 5), (4, 7)]);
    Ok(())
}

pub(super) fn ordered_sibling_plan(comparison: Comparison, seal: Seal) -> MatchPlan {
    MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: vec![],
                edges: vec![StructuralEdge {
                    navigation: Navigation::After,
                    through: EdgePath::Direct,
                    seal,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
                        line_spatial: LineSpatialFilter::Any,
                        element: MatchElement::Node,
                        kinds: vec![KindBits(2)],
                        tests: vec![StructuralTest::Join {
                            other_slot: Count(0),
                            other_prop: MatchProperty::Fact(SyntaxProperty::StaticName),
                            self_prop: MatchProperty::Fact(SyntaxProperty::StaticName),
                            comparison,
                        }],
                        edges: vec![],
                        capture: CaptureMode::Local,
                    },
                }],
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: vec![],
            or_groups: vec![],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    }
}

#[test]
fn prior_extrema_skip_provider_reads_when_the_comparison_slot_is_a_token()
-> Result<(), DirectTestError> {
    let mut provider = keyed_last_after_fixture();
    provider.nodes = vec![
        make_node(1, 0, 0, 3, vec![1]),
        make_leaf_node(2, 1, 0, 1, "a"),
    ];
    provider.tokens = vec![(
        0,
        SyntaxToken {
            kind: KindBits(9),
            field: FieldCode(0),
            span: span(2, 3),
            significance: TokenSignificance::Significant,
        },
    )];
    for (seal, count) in [(Seal::Exists, 0), (Seal::Absent, 1)] {
        let mut plan = ordered_sibling_plan(Comparison::Greater, seal);
        plan.first.root.element = MatchElement::Token;
        plan.first.root.kinds = vec![KindBits(9)];
        let hits = super::harness::run_fixture_plans(&provider, &[], &[plan], "token.txt", b"a ,")?;
        assert_eq!(hits.len(), count);
        assert_eq!(provider.fact_calls.get(), 0);
    }
    Ok(())
}

#[test]
fn prior_extrema_preserve_missing_keys_kinds_and_equal_values() -> Result<(), DirectTestError> {
    let mut provider = keyed_last_after_fixture();
    provider.nodes = vec![
        make_node(1, 0, 0, 8, (1..=8).collect()),
        make_node(2, 1, 0, 1, vec![]),
        make_leaf_node(3, 1, 1, 2, "z"),
        make_leaf_node(2, 1, 2, 3, "b"),
        make_leaf_node(2, 1, 3, 4, "b"),
        make_leaf_node(2, 1, 4, 5, "a"),
        make_node(2, 1, 5, 6, vec![]),
        make_leaf_node(2, 1, 6, 7, "b"),
        make_leaf_node(2, 1, 7, 8, "c"),
    ];
    for (op, seal, expected) in [
        (Comparison::Greater, Seal::Exists, vec![4]),
        (Comparison::AtLeast, Seal::Exists, vec![3, 4, 6]),
        (Comparison::Less, Seal::Exists, vec![6, 7]),
        (Comparison::AtMost, Seal::Exists, vec![3, 6, 7]),
        (Comparison::Greater, Seal::Absent, vec![0, 2, 3, 5, 6, 7]),
        (Comparison::Less, Seal::Absent, vec![0, 2, 3, 4, 5]),
    ] {
        let plan = ordered_sibling_plan(op, seal);
        let hits =
            super::harness::run_fixture_plans(&provider, &[], &[plan], "order.txt", b"_zbba_bc")?;
        let starts: Vec<_> = hits.iter().map(|hit| hit.start.0).collect();
        assert_eq!(starts, expected, "{op:?} {seal:?}");
    }
    Ok(())
}

#[test]
fn prior_extrema_read_sorted_siblings_a_linear_number_of_times() -> Result<(), DirectTestError> {
    let mut provider = keyed_last_after_fixture();
    provider.nodes = vec![make_node(1, 0, 0, 2048, (1..=2048).collect())];
    provider
        .nodes
        .extend((0..2048).map(|i| make_leaf_node(2, 1, i, i + 1, &format!("k{i:04}"))));
    let source = vec![b'x'; 2048];
    let plan = ordered_sibling_plan(Comparison::Greater, Seal::Exists);
    let hits = super::harness::run_fixture_plans(&provider, &[], &[plan], "order.txt", &source)?;
    assert_eq!(hits.len(), 0);
    let reads = provider.fact_calls.get();
    assert!((2048..=6 * 2048).contains(&reads), "fact reads: {reads}");
    Ok(())
}

#[test]
fn through_wrapper_pushes_extra_ancestors_for_not_exists_ancestor() {
    let src = b"wrapped direct";
    let provider = FixtureProvider {
        nodes: vec![
            make_node(10, 0, 0, 14, vec![1, 4]),
            make_node(1, 0, 0, 7, vec![2]),
            make_node(2, 1, 0, 7, vec![3]),
            make_node(3, 2, 0, 7, Vec::new()),
            make_node(1, 0, 8, 14, vec![5]),
            make_node(3, 1, 8, 14, Vec::new()),
        ],
        tokens: Vec::new(),
        comments: Vec::new(),
        scoped_directives: Vec::new(),
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
        directive_calls: Cell::new(0),
    };

    let rule = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(1)],
                tests: Vec::new(),
                edges: vec![StructuralEdge {
                    navigation: Navigation::Field(FieldCode(1)),
                    through: EdgePath::Through(Wrapper {
                        kind: KindBits(2),
                        field: FieldCode(2),
                    }),
                    seal: Seal::Exists,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
                        line_spatial: LineSpatialFilter::Any,
                        element: MatchElement::Node,
                        kinds: vec![KindBits(3)],
                        tests: Vec::new(),
                        edges: vec![StructuralEdge {
                            navigation: Navigation::Ancestor,
                            through: EdgePath::Direct,
                            seal: Seal::Absent,
                            key: EdgeKey::Unkeyed,
                            target: StructuralMatch {
                                line_spatial: LineSpatialFilter::Any,
                                element: MatchElement::Node,
                                kinds: vec![KindBits(2)],
                                tests: Vec::new(),
                                edges: Vec::new(),
                                capture: CaptureMode::Local,
                            },
                        }],
                        capture: CaptureMode::Local,
                    },
                }],
                capture: CaptureMode::Project,
            },
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };

    let hits = super::harness::run_fixture_plans(&provider, &[], &[rule], "t.py", src)
        .expect("execute through anc");
    let got: Vec<(u32, u32)> = hits.iter().map(|hit| (hit.start.0, hit.end.0)).collect();
    assert_eq!(
        got,
        vec![(8, 14)],
        "wrapper(2) traversed by `through` must be seen by `not exists ancestor`"
    );
}

#[test]
fn element_child_edge_matches_token_even_when_multiple_clauses_build_trie() {
    let src = b"node tok";
    let provider = FixtureProvider {
        nodes: vec![
            make_node(10, 0, 0, 8, vec![1, 3]),
            make_node(1, 0, 0, 4, vec![2]),
            make_node(2, 0, 0, 4, Vec::new()),
            make_node(1, 0, 5, 8, Vec::new()),
        ],
        tokens: vec![(
            3,
            SyntaxToken {
                kind: KindBits(9),
                field: FieldCode(0),
                span: span(5, 8),
                significance: TokenSignificance::Significant,
            },
        )],
        comments: Vec::new(),
        scoped_directives: Vec::new(),
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
        directive_calls: Cell::new(0),
    };

    let make_rule = || MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(1)],
                tests: Vec::new(),
                edges: vec![StructuralEdge {
                    navigation: Navigation::Child,
                    through: EdgePath::Direct,
                    seal: Seal::First,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
                        line_spatial: LineSpatialFilter::Any,
                        element: MatchElement::Element,
                        kinds: vec![KindBits(2), KindBits(9)],
                        tests: Vec::new(),
                        edges: Vec::new(),
                        capture: CaptureMode::Local,
                    },
                }],
                capture: CaptureMode::Project,
            },
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };

    let rules = vec![make_rule(), make_rule(), make_rule(), make_rule()];
    let hits = super::harness::run_fixture_plans(&provider, &[], &rules, "t.rs", src)
        .expect("execute element child");
    let rule0_hits: Vec<(u32, u32)> = hits
        .iter()
        .filter(|hit| hit.rule.0 == 0)
        .map(|hit| (hit.start.0, hit.end.0))
        .collect();
    assert_eq!(
        rule0_hits,
        vec![(0, 4), (5, 8)],
        "MatchElement::Element must match both node and token children"
    );
}
