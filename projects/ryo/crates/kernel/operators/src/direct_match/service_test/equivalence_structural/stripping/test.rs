//! Parent-edge stripping equivalence and mixed node/token root field-proof regressions.

#![cfg(test)]

use super::super::super::harness::fixtures::{
    self as harness, DirectTestError, FixtureNode, FixtureProvider, QuietKit,
};
use super::super::fixtures;
use crate::direct_match::concepts::compiler::factory as compiler_factory;
use crate::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use crate::direct_match::schema::DirectHit;
use ryo_language::walk::concepts::syntax_tree::schema::{NodeFacts, OperatorTag};
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort as _;
use ryo_language::{FieldCode, GrammarClosure, KindBits, SyntaxAcceptance, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, EmissionPolicy, LineSpatialFilter, MatchClause,
    MatchElement, MatchExtent, MatchPlan, Navigation, Seal, StructuralEdge, StructuralFactValue,
    StructuralMatch, StructuralTest,
};
use ryo_relations::description::types::WordText;
use ryo_relations::table::types::Count;
use std::cell::Cell;

/// Genuine unindexed brute-force reference oracle over `FixtureProvider` (bypasses compiler tries & VMs).
fn eval_parent_edges_oracle(
    provider: &FixtureProvider,
    root_kind: KindBits,
    edges: &[StructuralEdge],
) -> Vec<(u32, u32)> {
    let mut parent_of: Vec<Option<usize>> = vec![None; provider.nodes.len()];
    for (pidx, node) in provider.nodes.iter().enumerate() {
        for &cidx in &node.children {
            parent_of[cidx] = Some(pidx);
        }
    }
    let mut out = Vec::new();
    for (nidx, node) in provider.nodes.iter().enumerate() {
        if node.facts.kind != root_kind {
            continue;
        }
        let ok = edges.iter().all(|edge| {
            let Some(pidx) = parent_of[nidx] else {
                return matches!(edge.seal, Seal::Absent | Seal::Count(Count(0)));
            };
            let pnode = &provider.nodes[pidx];
            let kind_ok =
                edge.target.kinds.is_empty() || edge.target.kinds.contains(&pnode.facts.kind);
            let test_ok = edge.target.tests.iter().all(|test| {
                if let StructuralTest::Fact {
                    property: SyntaxProperty::StaticName,
                    comparison: Comparison::Equal,
                    value: StructuralFactValue::Bytes(word),
                } = test
                {
                    pnode.fact_name.as_deref() == Some(word.as_ref())
                } else {
                    true
                }
            });
            let matched_count = usize::from(kind_ok && test_ok);
            match edge.seal {
                Seal::Exists | Seal::First | Seal::Last => matched_count >= 1,
                Seal::Absent => matched_count == 0,
                Seal::Count(expected) => matched_count == expected.0,
                Seal::MoreThan(bound) => matched_count > bound.0,
            }
        });
        if ok {
            out.push((node.facts.span.start.0, node.facts.span.end.0));
        }
    }
    out
}

/// Constructs a parent-edge `StructuralEdge` for reversed-order stripping equivalence tests.
fn make_parent_edge(kind: u16, seal: Seal, name: Option<&str>) -> StructuralEdge {
    StructuralEdge {
        navigation: Navigation::Parent,
        through: EdgePath::Direct,
        seal,
        key: EdgeKey::Unkeyed,
        target: StructuralMatch {
            line_spatial: LineSpatialFilter::Any,
            element: MatchElement::Node,
            kinds: vec![KindBits(kind)],
            tests: name.map_or_else(Vec::new, |lit| {
                vec![StructuralTest::Fact {
                    property: SyntaxProperty::StaticName,
                    comparison: Comparison::Equal,
                    value: StructuralFactValue::Bytes(WordText::from(lit)),
                }]
            }),
            edges: Vec::new(),
            capture: CaptureMode::Local,
        },
    }
}

#[test]
fn parent_edge_stripping_preserves_distinct_parent_edges_in_both_orders_against_oracle()
-> Result<(), DirectTestError> {
    // Leaf(2) under Parent(20, "good") under Grandparent(10).
    let src = b"aa";
    let provider = FixtureProvider {
        nodes: vec![
            harness::make_node(1, 0, 0, 2, vec![1]),
            harness::make_node(10, 0, 0, 2, vec![2]),
            FixtureNode {
                facts: NodeFacts {
                    kind: KindBits(20),
                    field: FieldCode(0),
                    tag: OperatorTag::Absent,
                    span: harness::span(0, 2),
                },
                children: vec![3],
                fact_name: Some("good".to_owned()),
                fact_number: None,
            },
            harness::make_node(2, 0, 0, 2, Vec::new()),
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
    let make_plan = |edges: Vec<StructuralEdge>| MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: Vec::new(),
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
    let cases = [
        vec![
            make_parent_edge(20, Seal::Count(Count(1)), None),
            make_parent_edge(10, Seal::Exists, None),
        ],
        vec![
            make_parent_edge(10, Seal::Exists, None),
            make_parent_edge(20, Seal::Count(Count(1)), None),
        ],
        vec![
            make_parent_edge(20, Seal::Exists, Some("good")),
            make_parent_edge(10, Seal::Exists, None),
        ],
        vec![
            make_parent_edge(20, Seal::Count(Count(1)), None),
            make_parent_edge(20, Seal::Exists, None),
        ],
    ];
    let plans: Vec<MatchPlan> = cases.iter().cloned().map(make_plan).collect();
    let hits = harness::run_fixture_plans(&provider, &[], &plans, "par_order.rs", src)?;
    for (rule_idx, edges) in cases.iter().enumerate() {
        let expected = eval_parent_edges_oracle(&provider, KindBits(2), edges);
        let actual: Vec<(u32, u32)> = hits
            .iter()
            .filter(|hit| hit.rule.0 == rule_idx)
            .map(|hit| (hit.start.0, hit.end.0))
            .collect();
        assert_eq!(
            actual, expected,
            "parent rule {rule_idx} must match unindexed oracle"
        );
    }
    assert_eq!(
        hits.iter().filter(|hit| hit.rule.0 < 3).count(),
        0,
        "unsatisfiable parent conjunctions must produce zero hits"
    );
    assert_eq!(hits.iter().filter(|hit| hit.rule.0 == 3).count(), 1);
    Ok(())
}

#[test]
fn mixed_node_and_token_root_does_not_strip_node_only_field_proof_from_token_path()
-> Result<(), DirectTestError> {
    // Codex R2-P0-07 exact counterexample:
    // Root accepts BOTH node kind 1 and token kind 50 (`+`), requiring direct field(1) -> node kind 2.
    // Only node 1 has field(1) -> node 2; token 50 (`+`) has no AST field(1) and MUST NOT match.
    let src = b"lhs + rhs;";
    let provider = fixtures::mixed_token_node_provider();
    let grammar = vec![
        GrammarClosure {
            root: 1,
            children: vec![2, 3],
            descendants: vec![2, 3],
        },
        GrammarClosure {
            root: 2,
            children: Vec::new(),
            descendants: Vec::new(),
        },
        GrammarClosure {
            root: 3,
            children: Vec::new(),
            descendants: Vec::new(),
        },
    ];
    let mixed_root_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Element,
                kinds: vec![KindBits(1), KindBits(50)],
                tests: Vec::new(),
                edges: vec![StructuralEdge {
                    navigation: Navigation::Field(FieldCode(1)),
                    through: EdgePath::Direct,
                    seal: Seal::Exists,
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
                capture: CaptureMode::Project,
            },
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };
    let single_hits = harness::run_fixture_plans(
        &provider,
        &grammar,
        std::slice::from_ref(&mixed_root_plan),
        "mixed_root.rs",
        src,
    )?;
    let single_spans: Vec<(u32, u32)> = single_hits
        .iter()
        .map(|hit| (hit.start.0, hit.end.0))
        .collect();
    assert_eq!(
        single_spans,
        vec![(0, 10)],
        "token 50 at (4, 5) must NOT match"
    );

    let pack = vec![mixed_root_plan.clone(), mixed_root_plan];
    let compiled_pack = compiler_factory::new(QuietKit).compile_with_capabilities(
        &grammar,
        provider.capabilities(),
        &pack,
    )?;
    assert!(
        compiled_pack.profile.dag_coverage.direct_leaf_entries.0 >= 2,
        "mixed MatchElement::Element root must lower natively into DecisionDag DirectLeaf, got {:?}",
        compiled_pack.profile.dag_coverage
    );
    let pack_hits = harness::run_fixture_plans(&provider, &grammar, &pack, "mixed_root.rs", src)?;
    let rule0_spans: Vec<(u32, u32)> = pack_hits
        .iter()
        .filter(|hit| hit.rule.0 == 0)
        .map(|hit| (hit.start.0, hit.end.0))
        .collect();
    assert_eq!(rule0_spans, vec![(0, 10)]);
    Ok(())
}

fn anc_not_starts_plan(element: MatchElement, kinds: Vec<KindBits>, prefix: &str) -> MatchPlan {
    MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element,
                kinds,
                tests: Vec::new(),
                edges: vec![StructuralEdge {
                    navigation: Navigation::Ancestor,
                    through: EdgePath::Direct,
                    seal: Seal::Exists,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
                        line_spatial: LineSpatialFilter::Any,
                        element: MatchElement::Node,
                        kinds: vec![KindBits(1)],
                        tests: vec![StructuralTest::NotStartsWith(WordText::from(
                            prefix.to_owned(),
                        ))],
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
    }
}

#[test]
fn mixed_token_vm_does_not_collide_ancestor_memo_edge_ids_in_either_rule_order()
-> Result<(), DirectTestError> {
    // R8-P0-2 counterexample:
    // Rule 0: pure token root kind 50 with ancestor kind 1 not starting with "z" -> matches `+` (4, 5).
    // Rule 1: mixed element root kinds [2, 50] with ancestor kind 1 not starting with "lhs" -> matches nothing.
    // Both must match independent execution regardless of rule order ([Rule 0, Rule 1] and [Rule 1, Rule 0]).
    let src = b"lhs + rhs;";
    let provider = fixtures::mixed_token_node_provider();
    let grammar = vec![
        GrammarClosure {
            root: 1,
            children: vec![2, 3],
            descendants: vec![2, 3],
        },
        GrammarClosure {
            root: 2,
            children: Vec::new(),
            descendants: Vec::new(),
        },
        GrammarClosure {
            root: 3,
            children: Vec::new(),
            descendants: Vec::new(),
        },
    ];
    let rule0 = anc_not_starts_plan(MatchElement::Token, vec![KindBits(50)], "z");
    let rule1 = anc_not_starts_plan(
        MatchElement::Element,
        vec![KindBits(2), KindBits(50)],
        "lhs",
    );
    let spans_for = |hits: &[DirectHit], rule: usize| {
        let mut out: Vec<(u32, u32)> = hits
            .iter()
            .filter(|hit| hit.rule.0 == rule)
            .map(|hit| (hit.start.0, hit.end.0))
            .collect();
        out.sort_unstable();
        out
    };

    let indep0 = harness::run_fixture_plans(
        &provider,
        &grammar,
        std::slice::from_ref(&rule0),
        "edge_memo_0.rs",
        src,
    )?;
    let indep1 = harness::run_fixture_plans(
        &provider,
        &grammar,
        std::slice::from_ref(&rule1),
        "edge_memo_1.rs",
        src,
    )?;
    assert_eq!(spans_for(&indep0, 0), vec![(4, 5)]);
    assert_eq!(spans_for(&indep1, 0), Vec::new());

    let packed_01 = harness::run_fixture_plans(
        &provider,
        &grammar,
        &[rule0.clone(), rule1.clone()],
        "edge_memo_01.rs",
        src,
    )?;
    assert_eq!(spans_for(&packed_01, 0), spans_for(&indep0, 0));
    assert_eq!(spans_for(&packed_01, 1), spans_for(&indep1, 0));

    let packed_10 =
        harness::run_fixture_plans(&provider, &grammar, &[rule1, rule0], "edge_memo_10.rs", src)?;
    assert_eq!(spans_for(&packed_10, 0), spans_for(&indep1, 0));
    assert_eq!(spans_for(&packed_10, 1), spans_for(&indep0, 0));
    Ok(())
}
