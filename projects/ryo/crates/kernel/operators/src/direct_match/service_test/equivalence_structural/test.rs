//! Codex Round 1 structural predicate equivalence tests:
//! 1. Multiple parent/ancestor/nearest constraints on one shape (indexed vs unindexed equivalence).
//! 2. Overflowing kind buckets (`>= 256` distinct kinds in `KindLut` and end-to-end `DirectProgram`).
//! 3. Mixed token/node fields on one parent node.

#![cfg(test)]

use super::super::super::concepts::compiler;
use super::super::super::concepts::compiler::interface::CompilerServicePort as _;
use super::super::super::concepts::vm_ir::schema::TrieId;
use super::super::super::concepts::vm_trie::schema::{KindLut, SplitKey, TrieNode};
use super::super::super::interface::DirectMatchServicePort as _;
use super::super::super::schema::FileContext;
use super::super::harness::fixtures::{
    self as harness, DirectTestError, FixtureNode, FixtureProvider, QuietKit,
};
use ryo_language::author::types::ByteSlice;
use ryo_language::walk::concepts::syntax_tree::schema::{NodeFacts, OperatorTag};
use ryo_language::{FieldCode, GrammarClosure, KindBits, SyntaxAcceptance, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, EmissionPolicy, LineSpatialFilter, MatchClause,
    MatchElement, MatchExtent, MatchPlan, Navigation, Seal, StructuralEdge, StructuralFactValue,
    StructuralMatch, StructuralTest,
};
use ryo_relations::description::types::WordText;
use ryo_relations::table::types::Count;
use std::cell::Cell;

fn multi_parent_provider() -> FixtureProvider {
    let mk_named =
        |kind: u16, start: u32, end: u32, children: Vec<usize>, name: &str| FixtureNode {
            facts: NodeFacts {
                kind: KindBits(kind),
                field: FieldCode(0),
                tag: OperatorTag::Absent,
                span: harness::span(start, end),
            },
            children,
            fact_name: Some(name.to_owned()),
            fact_number: None,
        };
    FixtureProvider {
        nodes: vec![
            harness::make_node(1, 0, 0, 11, vec![1, 4, 7, 10]),
            harness::make_node(10, 0, 0, 2, vec![2]),
            mk_named(20, 0, 2, vec![3], "good"),
            harness::make_node(2, 0, 0, 2, Vec::new()),
            harness::make_node(10, 0, 3, 5, vec![5]),
            mk_named(20, 3, 5, vec![6], "bad"),
            harness::make_node(2, 0, 3, 5, Vec::new()),
            harness::make_node(11, 0, 6, 8, vec![8]),
            mk_named(20, 6, 8, vec![9], "good"),
            harness::make_node(2, 0, 6, 8, Vec::new()),
            harness::make_node(10, 0, 9, 11, vec![11]),
            harness::make_node(30, 0, 9, 11, vec![12]),
            mk_named(20, 9, 11, vec![13], "good"),
            harness::make_node(2, 0, 9, 11, Vec::new()),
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

fn multi_parent_plan() -> MatchPlan {
    let parent_kind_set = StructuralEdge {
        navigation: Navigation::Parent,
        through: EdgePath::Direct,
        seal: Seal::Exists,
        key: EdgeKey::Unkeyed,
        target: StructuralMatch {
            line_spatial: LineSpatialFilter::Any,
            element: MatchElement::Node,
            kinds: vec![KindBits(20), KindBits(21)],
            tests: Vec::new(),
            edges: Vec::new(),
            capture: CaptureMode::Local,
        },
    };
    let parent_named_with_gp = StructuralEdge {
        navigation: Navigation::Parent,
        through: EdgePath::Direct,
        seal: Seal::Exists,
        key: EdgeKey::Unkeyed,
        target: StructuralMatch {
            line_spatial: LineSpatialFilter::Any,
            element: MatchElement::Node,
            kinds: vec![KindBits(20), KindBits(22)],
            tests: vec![StructuralTest::Fact {
                property: SyntaxProperty::StaticName,
                comparison: Comparison::Equal,
                value: StructuralFactValue::Bytes(WordText::from("good")),
            }],
            edges: vec![StructuralEdge {
                navigation: Navigation::Parent,
                through: EdgePath::Direct,
                seal: Seal::Exists,
                key: EdgeKey::Unkeyed,
                target: StructuralMatch {
                    line_spatial: LineSpatialFilter::Any,
                    element: MatchElement::Node,
                    kinds: vec![KindBits(10)],
                    tests: Vec::new(),
                    edges: Vec::new(),
                    capture: CaptureMode::Local,
                },
            }],
            capture: CaptureMode::Local,
        },
    };
    let nearest_gp = StructuralEdge {
        navigation: Navigation::Nearest,
        through: EdgePath::Direct,
        seal: Seal::Exists,
        key: EdgeKey::Unkeyed,
        target: StructuralMatch {
            line_spatial: LineSpatialFilter::Any,
            element: MatchElement::Node,
            kinds: vec![KindBits(10)],
            tests: Vec::new(),
            edges: Vec::new(),
            capture: CaptureMode::Local,
        },
    };
    let no_barrier_ancestor = StructuralEdge {
        navigation: Navigation::Ancestor,
        through: EdgePath::Direct,
        seal: Seal::Absent,
        key: EdgeKey::Unkeyed,
        target: StructuralMatch {
            line_spatial: LineSpatialFilter::Any,
            element: MatchElement::Node,
            kinds: vec![KindBits(30)],
            tests: Vec::new(),
            edges: Vec::new(),
            capture: CaptureMode::Local,
        },
    };
    MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: Vec::new(),
                edges: vec![
                    parent_kind_set,
                    parent_named_with_gp,
                    nearest_gp,
                    no_barrier_ancestor,
                ],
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
fn multiple_parent_constraints_on_one_shape_match_unindexed_conjunction()
-> Result<(), DirectTestError> {
    let src = b"aa bb cc dd";
    let provider = multi_parent_provider();
    let target_plan = multi_parent_plan();

    let single_hits = harness::run_fixture_plans(
        &provider,
        &[],
        std::slice::from_ref(&target_plan),
        "p.rs",
        src,
    )?;
    let single_spans: Vec<(u32, u32)> = single_hits
        .iter()
        .map(|hit| (hit.start.0, hit.end.0))
        .collect();
    assert_eq!(single_spans, vec![(0, 2)]);

    let sibling_plan = |parent_kind: u16| MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: Vec::new(),
                edges: vec![StructuralEdge {
                    navigation: Navigation::Parent,
                    through: EdgePath::Direct,
                    seal: Seal::Exists,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
                        line_spatial: LineSpatialFilter::Any,
                        element: MatchElement::Node,
                        kinds: vec![KindBits(parent_kind)],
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
    let pack = vec![
        target_plan,
        sibling_plan(20),
        sibling_plan(21),
        sibling_plan(22),
        sibling_plan(23),
    ];
    let indexed_hits = harness::run_fixture_plans(&provider, &[], &pack, "p.rs", src)?;
    let indexed_rule0: Vec<(u32, u32)> = indexed_hits
        .iter()
        .filter(|hit| hit.rule.0 == 0)
        .map(|hit| (hit.start.0, hit.end.0))
        .collect();
    assert_eq!(indexed_rule0, single_spans);
    Ok(())
}

fn kind_lut_lookup(lut: &KindLut, kind: u16) -> Option<TrieId> {
    match lut {
        KindLut::Empty => None,
        KindLut::One(k0, id0) => (*k0 == kind).then_some(*id0),
        KindLut::Two(k0, id0, k1, id1) => {
            if *k0 == kind {
                Some(*id0)
            } else if *k1 == kind {
                Some(*id1)
            } else {
                None
            }
        }
        KindLut::Table(table) => {
            let slot = *table.kind_to_slot.get(usize::from(kind))?;
            if slot == u16::MAX {
                None
            } else {
                table.slots.get(usize::from(slot)).copied()
            }
        }
    }
}

fn program_max_kind_lut_slots(trie_arena: &[TrieNode]) -> usize {
    trie_arena
        .iter()
        .filter_map(|node| match node {
            TrieNode::Split {
                key:
                    SplitKey::ParentKind(KindLut::Table(table))
                    | SplitKey::Tag(KindLut::Table(table)),
                ..
            }
            | TrieNode::Parent {
                by_kind: KindLut::Table(table),
                ..
            }
            | TrieNode::ChildKind {
                by_kind: KindLut::Table(table),
                ..
            }
            | TrieNode::Field {
                by_kind: KindLut::Table(table),
                ..
            } => Some(table.slots.len()),
            TrieNode::SingleLeaf { .. }
            | TrieNode::DirectLeaf(_)
            | TrieNode::ResumeLeaf(_)
            | TrieNode::Leaf(_)
            | TrieNode::Split { .. }
            | TrieNode::Field { .. }
            | TrieNode::ChildKind { .. }
            | TrieNode::ChildFactScan(_)
            | TrieNode::Parent { .. }
            | TrieNode::ResetToRoot { .. } => None,
        })
        .max()
        .unwrap_or(0)
}

fn build_overflow_kind_grammar_and_plans(
    target_kind: u16,
    total_parent_kinds: u16,
) -> (Vec<GrammarClosure>, Vec<MatchPlan>) {
    let mut grammar = Vec::with_capacity(usize::from(total_parent_kinds) + 2);
    let parent_kind_list: Vec<u16> = (1_u16..=total_parent_kinds).collect();
    let mut root_descendants = parent_kind_list.clone();
    root_descendants.push(target_kind);
    grammar.push(GrammarClosure {
        root: 0,
        children: parent_kind_list,
        descendants: root_descendants,
    });
    for parent_kind in 1_u16..=total_parent_kinds {
        grammar.push(GrammarClosure {
            root: parent_kind,
            children: vec![target_kind],
            descendants: vec![target_kind],
        });
    }
    grammar.push(GrammarClosure {
        root: target_kind,
        children: Vec::new(),
        descendants: Vec::new(),
    });

    let plans = (1_u16..=total_parent_kinds)
        .map(|parent_kind| MatchPlan {
            first: MatchClause {
                root: StructuralMatch {
                    line_spatial: LineSpatialFilter::Any,
                    element: MatchElement::Node,
                    kinds: vec![KindBits(target_kind)],
                    tests: Vec::new(),
                    edges: vec![StructuralEdge {
                        navigation: Navigation::Parent,
                        through: EdgePath::Direct,
                        seal: Seal::Exists,
                        key: EdgeKey::Unkeyed,
                        target: StructuralMatch {
                            line_spatial: LineSpatialFilter::Any,
                            element: MatchElement::Node,
                            kinds: vec![KindBits(parent_kind)],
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
        })
        .collect();
    (grammar, plans)
}

#[test]
fn overflowing_kind_buckets_work_in_kind_lut_and_end_to_end_program() -> Result<(), DirectTestError>
{
    let compiler = compiler::factory::new(QuietKit);
    let target_kind: u16 = 500;
    let sparse_parent_kinds: Vec<u16> = (0_u16..268_u16).chain([512_u16, 1023_u16]).collect();
    let sparse_plans: Vec<MatchPlan> = sparse_parent_kinds
        .iter()
        .map(|&parent_kind| MatchPlan {
            first: MatchClause {
                root: StructuralMatch {
                    line_spatial: LineSpatialFilter::Any,
                    element: MatchElement::Node,
                    kinds: vec![KindBits(target_kind)],
                    tests: Vec::new(),
                    edges: vec![StructuralEdge {
                        navigation: Navigation::Parent,
                        through: EdgePath::Direct,
                        seal: Seal::Exists,
                        key: EdgeKey::Unkeyed,
                        target: StructuralMatch {
                            line_spatial: LineSpatialFilter::Any,
                            element: MatchElement::Node,
                            kinds: vec![KindBits(parent_kind)],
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
        })
        .collect();
    let sparse_program =
        compiler.compile_with_capabilities(&[], harness::test_caps(), &sparse_plans)?;
    let lut = sparse_program
        .body
        .trie_arena
        .iter()
        .find_map(|node| {
            if let TrieNode::Split {
                key: SplitKey::ParentKind(lut),
                ..
            }
            | TrieNode::Parent { by_kind: lut, .. } = node
            {
                Some(lut)
            } else {
                None
            }
        })
        .expect("sparse 270-bucket KindLut");
    assert!(matches!(lut, KindLut::Table(table) if table.slots.len() == 270));
    for &kind in &sparse_parent_kinds {
        assert!(kind_lut_lookup(lut, kind).is_some());
    }
    assert_eq!(kind_lut_lookup(lut, 268), None);
    assert_eq!(kind_lut_lookup(lut, 700), None);

    let (grammar, plans) = build_overflow_kind_grammar_and_plans(target_kind, 264);
    let program = compiler.compile_with_capabilities(
        &grammar,
        super::super::harness::fixtures::test_caps(),
        &plans,
    )?;
    assert!(
        program_max_kind_lut_slots(&program.body.trie_arena) >= 264,
        "compiled trie must exercise KindLut::Table with >= 256 buckets"
    );

    let probe_parents: [u16; 6] = [1, 255, 256, 257, 264, 300];
    let mut nodes = vec![harness::make_node(0, 0, 0, 12, vec![1, 3, 5, 7, 9, 11])];
    for (idx, &pkind) in probe_parents.iter().enumerate() {
        let off = u32::try_from(idx * 2).unwrap_or(0);
        let child_idx = nodes.len() + 1;
        nodes.push(harness::make_node(pkind, 0, off, off + 2, vec![child_idx]));
        nodes.push(harness::make_node(target_kind, 0, off, off + 2, Vec::new()));
    }
    let provider = FixtureProvider {
        nodes,
        tokens: Vec::new(),
        comments: Vec::new(),
        scoped_directives: Vec::new(),
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
        directive_calls: Cell::new(0),
    };
    let mut exec = harness::make_exec(&provider);
    let hits = exec
        .execute(
            &program,
            FileContext::from("many_kinds.rs"),
            ByteSlice::from(b"001122334455".as_slice()),
        )?
        .hits;
    let got: Vec<(usize, u32, u32)> = hits
        .iter()
        .map(|hit| (hit.rule.0, hit.start.0, hit.end.0))
        .collect();
    assert_eq!(
        got,
        vec![
            (0, 0, 2),
            (254, 2, 4),
            (255, 4, 6),
            (256, 6, 8),
            (263, 8, 10),
        ]
    );
    Ok(())
}

#[test]
fn mixed_token_and_node_fields_match_node_token_and_element_predicates()
-> Result<(), DirectTestError> {
    let src = b"lhs + rhs;";
    let provider = super::fixtures::mixed_token_node_provider();

    let field_edge = |field: u16,
                      element: MatchElement,
                      kinds: Vec<KindBits>,
                      seal: Seal,
                      text: Option<&str>| {
        let tests = text.map_or_else(Vec::new, |lit| {
            vec![StructuralTest::Source(WordText::from(lit))]
        });
        StructuralEdge {
            navigation: Navigation::Field(FieldCode(field)),
            through: EdgePath::Direct,
            seal,
            key: EdgeKey::Unkeyed,
            target: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element,
                kinds,
                tests,
                edges: Vec::new(),
                capture: CaptureMode::Local,
            },
        }
    };

    let mixed_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(1)],
                tests: Vec::new(),
                edges: vec![
                    field_edge(
                        1,
                        MatchElement::Node,
                        vec![KindBits(2)],
                        Seal::Exists,
                        Some("lhs"),
                    ),
                    field_edge(
                        1,
                        MatchElement::Token,
                        vec![KindBits(50)],
                        Seal::Exists,
                        Some("+"),
                    ),
                    field_edge(
                        1,
                        MatchElement::Element,
                        vec![KindBits(2), KindBits(50)],
                        Seal::Count(Count(2)),
                        None,
                    ),
                    field_edge(
                        2,
                        MatchElement::Token,
                        vec![KindBits(51)],
                        Seal::Exists,
                        Some(";"),
                    ),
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

    let unindexed = harness::run_fixture_plans(
        &provider,
        &[],
        std::slice::from_ref(&mixed_plan),
        "mixed.rs",
        src,
    )?;
    assert_eq!(unindexed.len(), 1);
    assert_eq!((unindexed[0].start.0, unindexed[0].end.0), (0, 10));

    let pack = vec![
        mixed_plan.clone(),
        mixed_plan.clone(),
        mixed_plan.clone(),
        mixed_plan,
    ];
    let indexed = harness::run_fixture_plans(&provider, &[], &pack, "mixed.rs", src)?;
    let rule0: Vec<(u32, u32)> = indexed
        .iter()
        .filter(|hit| hit.rule.0 == 0)
        .map(|hit| (hit.start.0, hit.end.0))
        .collect();
    assert_eq!(rule0, vec![(0, 10)]);
    Ok(())
}
