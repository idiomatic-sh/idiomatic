//! Wave B end-to-end tests: natural keys, text max, file-preorder streams, and correlated `not exists`.

#![cfg(test)]

use super::super::super::concepts::compiler::interface::CompilerServicePort as _;
use super::super::super::concepts::evaluator::interface::{
    EvalStreamInput, EvaluatorServicePort, EvaluatorStreamServicePort as _, EvaluatorStreamTarget,
    ExtractStreamInput,
};
use super::super::super::concepts::matched_hits::schema::{
    HitHeader, MatchedHits, SlabLen, SlabStart,
};
use super::super::super::concepts::program_ir::schema::{
    AncKindsRef, DirectBoundNode, RowStrategy,
};
use super::super::super::concepts::vm_ir::schema::{ClauseId, SourceBytes};
use super::super::super::concepts::{compiler, evaluator, flow_reachability};
use super::super::super::schema::{BoundSlot, DirectHit, FileContext, NodeIdentity};
use super::super::harness::fixtures::{
    self as harness, DirectTestError, FixtureNode, FixtureNodeId, FixtureProvider, FixtureTree,
    QuietKit,
};
use crate::compare::schema::{CompareCell, CompiledExtractColumn, CompiledExtractSpec};
use ryo_language::walk::concepts::syntax_tree::schema::{NodeFacts, OperatorTag};
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort as _;
use ryo_language::{FieldCode, KindBits, SyntaxAcceptance, SyntaxProperty};
use ryo_plan::compare_plan::types::{CompareCellType, ExtractExpr};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, EmissionPolicy, LineSpatialFilter, MatchClause,
    MatchCondition, MatchElement, MatchExtent, MatchPlan, MatchProperty, MatchValue, Navigation,
    OrBranches, Seal, Series, StructuralEdge, StructuralMatch, StructuralTest,
};
use ryo_relations::description::types::WordText;
use ryo_relations::table::types::Count;
use std::cell::Cell;

fn wave_b1_provider() -> FixtureProvider {
    FixtureProvider {
        nodes: vec![
            harness::make_node(1, 0, 0, 24, vec![1, 4]),
            FixtureNode {
                facts: NodeFacts {
                    kind: KindBits(2),
                    field: FieldCode(1),
                    tag: OperatorTag::Absent,
                    span: harness::span(0, 12),
                },
                children: vec![2, 3],
                fact_name: Some("ContainerA".to_owned()),
                fact_number: None,
            },
            harness::make_leaf_node(3, 2, 0, 5, "Item2"),
            harness::make_leaf_node(3, 2, 6, 12, "Item10"),
            FixtureNode {
                facts: NodeFacts {
                    kind: KindBits(2),
                    field: FieldCode(1),
                    tag: OperatorTag::Absent,
                    span: harness::span(13, 24),
                },
                children: vec![5, 6],
                fact_name: Some("ContainerB".to_owned()),
                fact_number: None,
            },
            harness::make_leaf_node(3, 2, 13, 18, "Alpha"),
            harness::make_leaf_node(3, 2, 19, 24, "Zebra"),
        ],
        tokens: Vec::new(),
        comments: Vec::new(),
        scoped_directives: Vec::new(),
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
        directive_calls: Cell::new(0),
    }
}

#[test]
fn wave_b1_lower_natural_key_and_text_max_evaluate_end_to_end() {
    let src = b"Item2 Item10 Alpha Zebra";
    let provider = wave_b1_provider();

    let rule_nat = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(3)],
                tests: Vec::new(),
                edges: Vec::new(),
                capture: CaptureMode::Project,
            },
            conditions: vec![
                MatchCondition {
                    left: MatchValue::Lower(Box::new(MatchValue::Read(
                        Count(0),
                        MatchProperty::File,
                    ))),
                    comparison: Comparison::Equal,
                    right: MatchValue::Bytes(WordText::from("test.py".to_owned())),
                },
                MatchCondition {
                    left: MatchValue::NaturalKey(Box::new(MatchValue::Lower(Box::new(
                        MatchValue::Read(Count(0), MatchProperty::Fact(SyntaxProperty::StaticName)),
                    )))),
                    comparison: Comparison::Less,
                    right: MatchValue::NaturalKey(Box::new(MatchValue::Bytes(WordText::from(
                        "item10".to_owned(),
                    )))),
                },
            ],
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };

    let rule_text_max = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: Vec::new(),
                edges: vec![StructuralEdge {
                    navigation: Navigation::Child,
                    through: EdgePath::Direct,
                    seal: Seal::Exists,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
                        line_spatial: LineSpatialFilter::Any,
                        element: MatchElement::Node,
                        kinds: vec![KindBits(3)],
                        tests: Vec::new(),
                        edges: Vec::new(),
                        capture: CaptureMode::Operand(Count(1)),
                    },
                }],
                capture: CaptureMode::Project,
            },
            conditions: vec![MatchCondition {
                left: MatchValue::Maximum(Series::Value(Box::new(MatchValue::Lower(Box::new(
                    MatchValue::Read(Count(1), MatchProperty::Fact(SyntaxProperty::StaticName)),
                ))))),
                comparison: Comparison::Equal,
                right: MatchValue::Bytes(WordText::from("zebra".to_owned())),
            }],
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };

    let hits =
        harness::run_fixture_plans(&provider, &[], &[rule_nat, rule_text_max], "TEST.PY", src)
            .expect("execute wave b1");
    let got: Vec<(usize, u32, u32)> = hits
        .iter()
        .map(|hit| (hit.rule.0, hit.start.0, hit.end.0))
        .collect();
    assert_eq!(got, vec![(0, 0, 5), (0, 13, 18), (1, 13, 24)]);
}

fn wave_b2_provider() -> FixtureProvider {
    FixtureProvider {
        nodes: vec![
            harness::make_node(1, 0, 0, 21, vec![1, 2, 3, 4]),
            harness::make_leaf_node(2, 1, 0, 5, "alpha"),
            harness::make_leaf_node(2, 1, 6, 10, "beta"),
            harness::make_leaf_node(2, 1, 11, 15, "beta"),
            harness::make_leaf_node(2, 1, 16, 21, "alpha"),
        ],
        tokens: Vec::new(),
        comments: Vec::new(),
        scoped_directives: Vec::new(),
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
        directive_calls: Cell::new(0),
    }
}

fn file_clause(conditions: Vec<MatchCondition>, or_groups: Vec<OrBranches>) -> MatchPlan {
    MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: Vec::new(),
                edges: Vec::new(),
                capture: CaptureMode::Project,
            },
            conditions,
            or_groups,
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    }
}

#[test]
fn wave_b2_file_preorder_stream_functions_evaluate_linearly() {
    let src = b"alpha beta beta alpha";
    let provider = wave_b2_provider();
    let name_expr = MatchValue::Read(Count(0), MatchProperty::Fact(SyntaxProperty::StaticName));

    let rule_prev = file_clause(
        vec![MatchCondition {
            left: MatchValue::PrevInFile(Box::new(name_expr.clone())),
            comparison: Comparison::Equal,
            right: name_expr.clone(),
        }],
        Vec::new(),
    );
    let repeats = prior_occurrences(SyntaxProperty::StaticName);
    let rule_counts = file_clause(
        vec![
            MatchCondition {
                left: MatchValue::PriorCountInFile(Box::new(name_expr.clone())),
                comparison: Comparison::Greater,
                right: MatchValue::Number(0_i64.into()),
            },
            MatchCondition {
                left: MatchValue::CountInFile(Box::new(name_expr.clone())),
                comparison: Comparison::Equal,
                right: MatchValue::Number(2_i64.into()),
            },
        ],
        Vec::new(),
    );
    let rule_or = file_clause(
        Vec::new(),
        vec![OrBranches(vec![
            vec![MatchCondition {
                left: MatchValue::FirstInFile(Box::new(name_expr.clone())),
                comparison: Comparison::Unequal,
                right: name_expr.clone(),
            }],
            vec![MatchCondition {
                left: MatchValue::PriorCountInFile(Box::new(name_expr)),
                comparison: Comparison::Equal,
                right: MatchValue::Number(1_i64.into()),
            }],
        ])],
    );

    let hits = harness::run_fixture_plans(
        &provider,
        &[],
        &[rule_prev, rule_counts.clone(), rule_or, repeats.clone()],
        "a.py",
        src,
    )
    .expect("execute wave b2");
    let got: Vec<(usize, u32, u32)> = hits
        .iter()
        .map(|hit| (hit.rule.0, hit.start.0, hit.end.0))
        .collect();
    assert_eq!(
        got,
        vec![
            (0, 11, 15),
            (1, 11, 15),
            (1, 16, 21),
            (2, 6, 10),
            (2, 11, 15),
            (2, 16, 21),
            (3, 11, 15),
            (3, 16, 21),
        ]
    );

    // Each key appears twice. A late arrival can displace a previously
    // withheld anchor, so compare to the full ordered count expression.
    let mut out_of_order = wave_b2_provider();
    out_of_order.nodes[0].children = vec![4, 3, 1, 2];
    let shuffled =
        harness::run_fixture_plans(&out_of_order, &[], &[repeats, rule_counts], "sample", src)
            .expect("out-of-order duplicates");
    let spans: Vec<_> = shuffled
        .iter()
        .map(|hit| (hit.rule.0, hit.start.0, hit.end.0))
        .collect();
    assert_eq!(
        spans,
        vec![(0, 11, 15), (0, 16, 21), (1, 11, 15), (1, 16, 21)]
    );
}

fn prior_occurrences(property: SyntaxProperty) -> MatchPlan {
    file_clause(
        vec![MatchCondition {
            left: MatchValue::PriorCountInFile(Box::new(MatchValue::Read(
                Count(0),
                MatchProperty::Fact(property),
            ))),
            comparison: Comparison::Greater,
            right: MatchValue::Number(0_i64.into()),
        }],
        Vec::new(),
    )
}

#[test]
fn wave_b2_numeric_flags_partition_by_value() -> Result<(), DirectTestError> {
    let mut provider = wave_b2_provider();
    for (node, flag) in provider.nodes[1..].iter_mut().zip([0, 1, 0, 1]) {
        node.fact_number = Some(flag);
    }
    let hits = harness::run_fixture_plans(
        &provider,
        &[],
        &[prior_occurrences(SyntaxProperty::StringRaw)],
        "sample",
        b"alpha beta beta alpha",
    )?;
    let starts: Vec<_> = hits.iter().map(|hit| hit.start.0).collect();
    assert_eq!(starts, [11, 16]);
    Ok(())
}

#[test]
fn wave_b2_exact_ties_and_displaced_first_across_chunks() -> Result<(), DirectTestError> {
    let reader = evaluator::factory::new(flow_reachability::factory::new(QuietKit), QuietKit);
    check_repeat_chunks(&reader)
}

fn check_repeat_chunks<E>(reader: &E) -> Result<(), DirectTestError>
where
    E: EvaluatorServicePort,
{
    let mut provider = wave_b2_provider();
    // Identical source positions use arrival order. The other key arrives
    // backwards, so its earlier occurrence displaces the first chunk's row.
    provider.nodes[4].facts.span = provider.nodes[1].facts.span;
    provider.nodes[4].facts.kind = KindBits(3);
    let mut plan = prior_occurrences(SyntaxProperty::StaticName);
    plan.first.root.kinds.push(KindBits(3));
    let program = compiler::factory::new(QuietKit).compile_with_capabilities(
        &[],
        provider.capabilities(),
        &[plan],
    )?;
    assert!(matches!(
        program.body.clauses[0].rows,
        RowStrategy::Repeated(_)
    ));
    let tree = FixtureTree(&provider);
    let file = FileContext::from("sample");
    let source = SourceBytes(b"alpha beta beta alpha");
    let specs = [CompiledExtractSpec {
        relation_index: 0,
        columns: Box::new([CompiledExtractColumn {
            cell_type: CompareCellType::Number,
            expr: ExtractExpr::Scalar(MatchValue::Read(Count(0), MatchProperty::Start)),
            regexes: Box::new([]),
            reads: Box::new([]),
        }]),
    }];
    let push_single_root = |slab: &mut MatchedHits<FixtureNodeId>, index: usize| {
        let facts = provider.nodes[index].facts;
        let start = SlabStart(u32::try_from(slab.bindings.len()).unwrap_or(0));
        slab.bindings.push(BoundSlot {
            slot: Count(0),
            id: NodeIdentity {
                start: facts.span.start,
                end: facts.span.end,
                kind: facts.kind,
            },
            start: facts.span.start,
            end: facts.span.end,
            field_index: Count(0),
            node: DirectBoundNode::Node(FixtureNodeId(index)),
            anc_ref: AncKindsRef::None,
        });
        slab.headers.push(HitHeader {
            clause: ClauseId(0),
            bindings_start: start,
            bindings_len: SlabLen(1),
            anc_start: SlabStart(0),
            anc_len: SlabLen(0),
        });
    };
    let mut hits = Vec::new();
    let mut noop = |_: &[DirectHit]| Ok(());
    let mut extraction = E::Stream::from((
        reader,
        &tree,
        EvaluatorStreamTarget::Extract(ExtractStreamInput {
            program: &program,
            specs: &specs,
            file,
            source,
        }),
        &mut noop,
    ));
    let tail = {
        let mut on_hit = |chunk: &[DirectHit]| {
            hits.extend_from_slice(chunk);
            Ok(())
        };
        let mut findings = E::Stream::from((
            reader,
            &tree,
            EvaluatorStreamTarget::Evaluate(EvalStreamInput {
                program: &program,
                file,
                source,
            }),
            &mut on_hit,
        ));
        for nodes in [[1, 3], [4, 2]] {
            let mut rows = MatchedHits {
                headers: Vec::new(),
                bindings: Vec::new(),
                anc_counts: Vec::new(),
            };
            let mut captures = MatchedHits {
                headers: Vec::new(),
                bindings: Vec::new(),
                anc_counts: Vec::new(),
            };
            for index in nodes {
                push_single_root(&mut rows, index);
                push_single_root(&mut captures, index);
            }
            findings.push_eval_chunk(&mut rows)?;
            extraction.push_extract_chunk(&mut captures)?;
        }
        findings.finish_eval(&mut MatchedHits {
            headers: Vec::new(),
            bindings: Vec::new(),
            anc_counts: Vec::new(),
        })?
    };
    hits.extend(tail.hits);
    let anchors: Vec<_> = hits
        .iter()
        .map(|hit| (hit.start.0, hit.id.kind.0))
        .collect();
    assert_eq!(anchors, [(0, 3), (11, 2)]);
    let extracted = extraction.finish_extract(&mut MatchedHits {
        headers: Vec::new(),
        bindings: Vec::new(),
        anc_counts: Vec::new(),
    })?;
    assert_eq!(extracted.0.len(), 2);
    assert_eq!(extracted.0[0].row.cells.as_ref(), &[CompareCell::Number(0)]);
    assert_eq!(
        extracted.0[1].row.cells.as_ref(),
        &[CompareCell::Number(11)]
    );
    Ok(())
}

fn wave_b3_provider() -> FixtureProvider {
    FixtureProvider {
        nodes: vec![
            harness::make_node(1, 0, 0, 20, vec![1, 5]),
            FixtureNode {
                facts: NodeFacts {
                    kind: KindBits(2),
                    field: FieldCode(1),
                    tag: OperatorTag::Absent,
                    span: harness::span(0, 8),
                },
                children: vec![2, 3],
                fact_name: Some("x".to_owned()),
                fact_number: None,
            },
            harness::make_leaf_node(3, 2, 0, 1, "x"),
            harness::make_node(4, 3, 4, 8, vec![4]),
            harness::make_leaf_node(3, 4, 6, 7, "x"),
            FixtureNode {
                facts: NodeFacts {
                    kind: KindBits(2),
                    field: FieldCode(1),
                    tag: OperatorTag::Absent,
                    span: harness::span(11, 19),
                },
                children: vec![6, 7],
                fact_name: Some("y".to_owned()),
                fact_number: None,
            },
            harness::make_leaf_node(3, 2, 11, 12, "y"),
            harness::make_node(4, 3, 15, 19, vec![8]),
            harness::make_leaf_node(3, 4, 17, 18, "z"),
        ],
        tokens: Vec::new(),
        comments: Vec::new(),
        scoped_directives: Vec::new(),
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
        directive_calls: Cell::new(0),
    }
}

fn not_exists_rhs_ref_edge(tests: Vec<StructuralTest>) -> StructuralEdge {
    StructuralEdge {
        navigation: Navigation::Field(FieldCode(3)),
        through: EdgePath::Direct,
        seal: Seal::Absent,
        key: EdgeKey::Unkeyed,
        target: StructuralMatch {
            line_spatial: LineSpatialFilter::Any,
            element: MatchElement::Node,
            kinds: Vec::new(),
            tests: Vec::new(),
            edges: vec![StructuralEdge {
                navigation: Navigation::Descendant,
                through: EdgePath::Direct,
                seal: Seal::Exists,
                key: EdgeKey::Unkeyed,
                target: StructuralMatch {
                    line_spatial: LineSpatialFilter::Any,
                    element: MatchElement::Node,
                    kinds: vec![KindBits(3)],
                    tests,
                    edges: Vec::new(),
                    capture: CaptureMode::Local,
                },
            }],
            capture: CaptureMode::Local,
        },
    }
}

#[test]
fn wave_b3_correlated_not_exists_joins_enforce_root_and_sibling_order() {
    let src = b"x = f(x)\n  y = f(z)\n";
    let provider = wave_b3_provider();

    let rule_sibling = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: Vec::new(),
                edges: vec![
                    StructuralEdge {
                        navigation: Navigation::Child,
                        through: EdgePath::Direct,
                        seal: Seal::Exists,
                        key: EdgeKey::Unkeyed,
                        target: StructuralMatch {
                            line_spatial: LineSpatialFilter::Any,
                            element: MatchElement::Node,
                            kinds: vec![KindBits(3)],
                            tests: Vec::new(),
                            edges: Vec::new(),
                            capture: CaptureMode::Operand(Count(1)),
                        },
                    },
                    not_exists_rhs_ref_edge(vec![StructuralTest::Join {
                        other_slot: Count(1),
                        other_prop: MatchProperty::Fact(SyntaxProperty::StaticName),
                        self_prop: MatchProperty::Fact(SyntaxProperty::StaticName),
                        comparison: Comparison::Equal,
                    }]),
                ],
                capture: CaptureMode::Project,
            },
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };

    let rule_root = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: Vec::new(),
                edges: vec![not_exists_rhs_ref_edge(vec![
                    StructuralTest::Join {
                        other_slot: Count(0),
                        other_prop: MatchProperty::Fact(SyntaxProperty::StaticName),
                        self_prop: MatchProperty::Fact(SyntaxProperty::StaticName),
                        comparison: Comparison::Equal,
                    },
                    StructuralTest::Join {
                        other_slot: Count(0),
                        other_prop: MatchProperty::Start,
                        self_prop: MatchProperty::Start,
                        comparison: Comparison::Greater,
                    },
                ])],
                capture: CaptureMode::Project,
            },
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };

    let hits = harness::run_fixture_plans(&provider, &[], &[rule_sibling, rule_root], "a.py", src)
        .expect("execute wave b3");
    let got: Vec<(usize, u32, u32)> = hits
        .iter()
        .map(|hit| (hit.rule.0, hit.start.0, hit.end.0))
        .collect();
    assert_eq!(got, vec![(0, 11, 19), (1, 11, 19)]);
}
