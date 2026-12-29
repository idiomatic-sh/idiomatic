//! Structural axis navigation, seals, extents, reentrancy, ordinals, and zero-width sibling tests.

use super::super::concepts::compiler;
use super::super::concepts::compiler::interface::CompilerServicePort as _;
use super::super::interface::DirectMatchServicePort as _;
use super::super::schema::{FileContext, ScreenMode};
use super::harness::{
    self, DirectTestError, FixtureNode, FixtureProvider, QuietKit, make_exec, span,
    sparse_grammar_fixture,
};
use ryo_language::author::types::ByteSlice;
use ryo_language::walk::concepts::syntax_tree::schema::{
    NodeFacts, OperatorTag, SyntaxToken, TokenSignificance,
};
use ryo_language::{
    ByteSpan, FieldCode, GrammarClosure, KindBits, Offset, SyntaxAcceptance, SyntaxProperty,
};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, EmissionPolicy, LineSpatialFilter, MatchClause,
    MatchCondition, MatchElement, MatchExtent, MatchPlan, MatchProperty, MatchValue, Navigation,
    Seal, Series, StructuralEdge, StructuralMatch, StructuralTest,
};
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;
use std::cell::Cell;

fn axes_provider() -> FixtureProvider {
    let mk = |kind, field, start, end, children, fact_number| FixtureNode {
        facts: NodeFacts {
            kind: KindBits(kind),
            field: FieldCode(field),
            tag: OperatorTag::Absent,
            span: span(start, end),
        },
        children,
        fact_name: None,
        fact_number,
    };
    FixtureProvider {
        nodes: vec![
            mk(1, 0, 0, 10, vec![1, 2, 3], None),
            mk(2, 1, 0, 1, vec![], Some(10)),
            mk(2, 1, 4, 5, vec![4, 6], Some(25)),
            mk(2, 1, 8, 9, vec![], Some(5)),
            mk(7, 0, 4, 5, vec![5], None),
            mk(8, 0, 4, 5, vec![], None),
            mk(8, 0, 4, 5, vec![], None),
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

fn item_shape(capture: CaptureMode) -> StructuralMatch {
    StructuralMatch {
        line_spatial: LineSpatialFilter::Any,
        element: MatchElement::Node,
        kinds: vec![KindBits(2)],
        tests: vec![],
        edges: vec![],
        capture,
    }
}

#[test]
fn axes_seals_and_extents() {
    let provider = axes_provider();
    let plan_axes = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: vec![],
                edges: vec![
                    StructuralEdge {
                        navigation: Navigation::Prev,
                        through: EdgePath::Direct,
                        seal: Seal::Exists,
                        key: EdgeKey::Unkeyed,
                        target: item_shape(CaptureMode::Operand(Count(1))),
                    },
                    StructuralEdge {
                        navigation: Navigation::Next,
                        through: EdgePath::Direct,
                        seal: Seal::Exists,
                        key: EdgeKey::Unkeyed,
                        target: item_shape(CaptureMode::Local),
                    },
                    StructuralEdge {
                        navigation: Navigation::Parent,
                        through: EdgePath::Direct,
                        seal: Seal::Exists,
                        key: EdgeKey::Unkeyed,
                        target: StructuralMatch {
                            line_spatial: LineSpatialFilter::Any,
                            element: MatchElement::Node,
                            kinds: vec![KindBits(1)],
                            tests: vec![],
                            edges: vec![],
                            capture: CaptureMode::Local,
                        },
                    },
                    StructuralEdge {
                        navigation: Navigation::Descendant,
                        through: EdgePath::Outside(vec![KindBits(7)]),
                        seal: Seal::Count(Count(1)),
                        key: EdgeKey::Unkeyed,
                        target: StructuralMatch {
                            line_spatial: LineSpatialFilter::Any,
                            element: MatchElement::Node,
                            kinds: vec![KindBits(8)],
                            tests: vec![],
                            edges: vec![],
                            capture: CaptureMode::Local,
                        },
                    },
                ],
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
    let program = compiler
        .compile_with_capabilities(&[], harness::test_caps(), &[plan_axes])
        .expect("compile");
    let exec = make_exec(&provider);
    let mut scratch = exec.new_scratch();
    let hits = exec
        .execute(
            &mut scratch,
            &program,
            FileContext::from("src/m.rs"),
            ByteSlice::from(b"a + b + c\n".as_slice()),
            ScreenMode::Screened,
        )
        .expect("execute")
        .hits;
    assert_eq!(hits.len(), 1);
    assert_eq!((hits[0].rule.0, hits[0].start.0, hits[0].end.0), (0, 0, 5));
}

#[test]
fn windows_and_dedup() {
    let provider = axes_provider();
    let plan_window = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(1)],
                tests: vec![],
                edges: vec![StructuralEdge {
                    navigation: Navigation::Child,
                    through: EdgePath::Direct,
                    seal: Seal::MoreThan(Count(2)),
                    key: EdgeKey::Unkeyed,
                    target: item_shape(CaptureMode::Operand(Count(1))),
                }],
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: vec![MatchCondition {
                left: MatchValue::Number(25_i64.into()),
                comparison: Comparison::Equal,
                right: MatchValue::Maximum(Series::Column(Count(1), SyntaxProperty::NumericValue)),
            }],
            or_groups: vec![],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };

    let compiler = compiler::factory::new(QuietKit);
    let program = compiler
        .compile_with_capabilities(&[], harness::test_caps(), &[plan_window])
        .expect("compile");
    let exec = make_exec(&provider);
    let mut scratch = exec.new_scratch();
    let hits = exec
        .execute(
            &mut scratch,
            &program,
            FileContext::from("src/m.rs"),
            ByteSlice::from(b"a + b + c\n".as_slice()),
            ScreenMode::Screened,
        )
        .expect("execute")
        .hits;
    assert_eq!(hits.len(), 1);
    assert_eq!((hits[0].rule.0, hits[0].start.0, hits[0].end.0), (0, 0, 10));
}

fn reentrancy_fixture() -> FixtureProvider {
    FixtureProvider {
        nodes: vec![
            FixtureNode {
                facts: NodeFacts {
                    kind: KindBits(1),
                    field: FieldCode(0),
                    tag: OperatorTag::Absent,
                    span: ByteSpan {
                        start: Offset(0),
                        end: Offset(5),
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
                        end: Offset(1),
                    },
                },
                children: vec![],
                fact_name: None,
                fact_number: None,
            },
            FixtureNode {
                facts: NodeFacts {
                    kind: KindBits(3),
                    field: FieldCode(2),
                    tag: OperatorTag::Absent,
                    span: ByteSpan {
                        start: Offset(4),
                        end: Offset(5),
                    },
                },
                children: vec![],
                fact_name: None,
                fact_number: None,
            },
        ],
        tokens: vec![
            (
                0,
                SyntaxToken {
                    kind: KindBits(60),
                    field: FieldCode(0),
                    span: ByteSpan {
                        start: Offset(1),
                        end: Offset(2),
                    },
                    significance: TokenSignificance::Trivia,
                },
            ),
            (
                0,
                SyntaxToken {
                    kind: KindBits(61),
                    field: FieldCode(0),
                    span: ByteSpan {
                        start: Offset(2),
                        end: Offset(3),
                    },
                    significance: TokenSignificance::Significant,
                },
            ),
            (
                0,
                SyntaxToken {
                    kind: KindBits(60),
                    field: FieldCode(0),
                    span: ByteSpan {
                        start: Offset(3),
                        end: Offset(4),
                    },
                    significance: TokenSignificance::Trivia,
                },
            ),
        ],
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
fn child_parent_child_reentrancy_preserved() -> Result<(), DirectTestError> {
    let source = b"x + y";
    let provider = reentrancy_fixture();
    let reentrant_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(1)],
                tests: vec![],
                edges: vec![StructuralEdge {
                    navigation: Navigation::Field(FieldCode(1)),
                    through: EdgePath::Direct,
                    seal: Seal::Exists,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
                        line_spatial: LineSpatialFilter::Any,
                        element: MatchElement::Node,
                        kinds: vec![KindBits(2)],
                        tests: vec![],
                        edges: vec![StructuralEdge {
                            navigation: Navigation::Parent,
                            through: EdgePath::Direct,
                            seal: Seal::Exists,
                            key: EdgeKey::Unkeyed,
                            target: StructuralMatch {
                                line_spatial: LineSpatialFilter::Any,
                                element: MatchElement::Node,
                                kinds: vec![KindBits(1)],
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
                                        capture: CaptureMode::Local,
                                    },
                                }],
                                capture: CaptureMode::Local,
                            },
                        }],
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
    };
    let hits = harness::run_fixture_plans(&provider, &[], &[reentrant_plan], "src/c.ts", source)?;
    assert_eq!(hits.len(), 1);
    assert_eq!((hits[0].rule.0, hits[0].start.0, hits[0].end.0), (0, 0, 5));
    Ok(())
}

fn token_index_plan() -> MatchPlan {
    MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(1)],
                tests: vec![],
                edges: vec![StructuralEdge {
                    navigation: Navigation::Child,
                    through: EdgePath::Direct,
                    seal: Seal::Exists,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
                        line_spatial: LineSpatialFilter::Any,
                        element: MatchElement::Token,
                        kinds: vec![KindBits(61)],
                        tests: vec![],
                        edges: vec![],
                        capture: CaptureMode::Project,
                    },
                }],
                capture: CaptureMode::Local,
            },
            extent: MatchExtent::Single,
            conditions: vec![MatchCondition {
                left: MatchValue::Read(Count(0), MatchProperty::FieldIndex),
                comparison: Comparison::Equal,
                right: MatchValue::Number(1_i64.into()),
            }],
            or_groups: vec![],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    }
}

#[test]
fn child_token_field_index_preserves_unfiltered_ordinal() -> Result<(), DirectTestError> {
    let source = b"x + y";
    let provider = reentrancy_fixture();
    let index_plan = token_index_plan();
    let hits = harness::run_fixture_plans(&provider, &[], &[index_plan], "src/c.ts", source)?;
    assert_eq!(hits.len(), 1);
    assert_eq!((hits[0].rule.0, hits[0].start.0, hits[0].end.0), (0, 2, 3));
    Ok(())
}

#[test]
fn token_root_field_index_preserves_unfiltered_ordinal() -> Result<(), DirectTestError> {
    let source = b"x + y";
    let provider = reentrancy_fixture();
    let token_root_index_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Token,
                kinds: vec![KindBits(61)],
                tests: vec![],
                edges: vec![],
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: vec![MatchCondition {
                left: MatchValue::Read(Count(0), MatchProperty::FieldIndex),
                comparison: Comparison::Equal,
                right: MatchValue::Number(1_i64.into()),
            }],
            or_groups: vec![],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };
    let hits = harness::run_fixture_plans(
        &provider,
        &[],
        &[token_root_index_plan],
        "src/tok_idx.ts",
        source,
    )?;
    assert_eq!(hits.len(), 1);
    assert_eq!((hits[0].start.0, hits[0].end.0), (2, 3));
    Ok(())
}

#[test]
fn sparse_grammar_descendant_never_skips_undeclared_intermediate_kind()
-> Result<(), DirectTestError> {
    let source = b"abc";
    let provider = sparse_grammar_fixture();
    let sparse_grammar = [GrammarClosure {
        root: 1,
        children: vec![],
        descendants: vec![3],
    }];
    let plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(1)],
                tests: vec![],
                edges: vec![StructuralEdge {
                    navigation: Navigation::Descendant,
                    through: EdgePath::Direct,
                    seal: Seal::Exists,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
                        line_spatial: LineSpatialFilter::Any,
                        element: MatchElement::Node,
                        kinds: vec![KindBits(3)],
                        tests: vec![],
                        edges: vec![],
                        capture: CaptureMode::Project,
                    },
                }],
                capture: CaptureMode::Local,
            },
            extent: MatchExtent::Single,
            conditions: vec![],
            or_groups: vec![],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };
    let hits =
        harness::run_fixture_plans(&provider, &sparse_grammar, &[plan], "src/sparse.ts", source)?;
    assert_eq!(hits.len(), 1);
    assert_eq!((hits[0].start.0, hits[0].end.0), (1, 2));
    Ok(())
}

fn zero_width_siblings_fixture() -> FixtureProvider {
    let tok = |kind: u16, start: u32, end: u32| {
        (
            0_usize,
            SyntaxToken {
                kind: KindBits(kind),
                field: FieldCode(0),
                span: ByteSpan {
                    start: Offset(start),
                    end: Offset(end),
                },
                significance: TokenSignificance::Significant,
            },
        )
    };
    FixtureProvider {
        nodes: vec![FixtureNode {
            facts: NodeFacts {
                kind: KindBits(1),
                field: FieldCode(0),
                tag: OperatorTag::Absent,
                span: ByteSpan {
                    start: Offset(0),
                    end: Offset(2),
                },
            },
            children: vec![],
            fact_name: None,
            fact_number: None,
        }],
        tokens: vec![tok(60, 0, 1), tok(62, 1, 1), tok(62, 1, 1), tok(61, 1, 2)],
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
fn identical_zero_width_sibling_tokens_keep_distinct_prev_and_next() -> Result<(), DirectTestError>
{
    let source = b"ab";
    let provider = zero_width_siblings_fixture();
    let plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(1)],
                tests: vec![],
                edges: vec![StructuralEdge {
                    navigation: Navigation::Child,
                    through: EdgePath::Direct,
                    seal: Seal::Exists,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
                        line_spatial: LineSpatialFilter::Any,
                        element: MatchElement::Token,
                        kinds: vec![KindBits(62)],
                        tests: vec![],
                        edges: vec![
                            StructuralEdge {
                                navigation: Navigation::Prev,
                                through: EdgePath::Direct,
                                seal: Seal::Exists,
                                key: EdgeKey::Unkeyed,
                                target: StructuralMatch {
                                    line_spatial: LineSpatialFilter::Any,
                                    element: MatchElement::Token,
                                    kinds: vec![KindBits(62)],
                                    tests: vec![],
                                    edges: vec![],
                                    capture: CaptureMode::Local,
                                },
                            },
                            StructuralEdge {
                                navigation: Navigation::Next,
                                through: EdgePath::Direct,
                                seal: Seal::Exists,
                                key: EdgeKey::Unkeyed,
                                target: StructuralMatch {
                                    line_spatial: LineSpatialFilter::Any,
                                    element: MatchElement::Token,
                                    kinds: vec![KindBits(61)],
                                    tests: vec![],
                                    edges: vec![],
                                    capture: CaptureMode::Local,
                                },
                            },
                        ],
                        capture: CaptureMode::Project,
                    },
                }],
                capture: CaptureMode::Local,
            },
            extent: MatchExtent::Single,
            conditions: vec![],
            or_groups: vec![],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };
    let hits = harness::run_fixture_plans(&provider, &[], &[plan], "src/zw.py", source)?;
    assert_eq!(hits.len(), 1);
    assert_eq!((hits[0].start.0, hits[0].end.0), (1, 1));
    Ok(())
}

#[test]
fn prior_extrema_token_index_is_independent_of_warm_granularity() -> Result<(), DirectTestError> {
    let mut token = token_index_plan();
    token.first.root.kinds = vec![KindBits(3)];
    token.first.root.edges[0].navigation = Navigation::Prior;
    let cold = harness::run_fixture_plans(
        &reentrancy_fixture(),
        &[],
        std::slice::from_ref(&token),
        "ordinal.txt",
        b"x + y",
    )?;
    assert_eq!(cold.len(), 1);
    assert_eq!((cold[0].start.0, cold[0].end.0), (2, 3));
    let mut plans = Vec::new();
    for nav in [Navigation::Prior, Navigation::Prev] {
        let mut warm = token.clone();
        warm.first.root.kinds = vec![KindBits(2)];
        let edge = &mut warm.first.root.edges[0];
        edge.navigation = nav;
        edge.target.element = MatchElement::Node;
        edge.target.kinds = vec![KindBits(2)];
        warm.first.conditions.clear();
        plans.push(warm);
    }
    plans.push(token);
    let hits =
        harness::run_fixture_plans(&reentrancy_fixture(), &[], &plans, "ordinal.txt", b"x + y")?;
    assert_eq!(hits.len(), 1);
    assert_eq!((hits[0].rule.0, hits[0].start.0, hits[0].end.0), (2, 2, 3));
    Ok(())
}

#[test]
fn prior_extrema_trivia_owner_keeps_its_significant_predecessor() -> Result<(), DirectTestError> {
    let mut plan = token_index_plan();
    plan.first.root.capture = CaptureMode::Project;
    plan.first.conditions[0].right = MatchValue::Number(0_i64.into());
    let mut prior = plan.first.root.edges[0].clone();
    prior.target.capture = CaptureMode::Local;
    prior.navigation = Navigation::Prior;
    let space = &mut plan.first.root.edges[0].target;
    space.capture = CaptureMode::Local;
    space.kinds = vec![KindBits(60)];
    space.edges.push(prior);
    let hits =
        harness::run_fixture_plans(&reentrancy_fixture(), &[], &[plan], "ordinal.txt", b"x + y")?;
    assert_eq!(hits.len(), 1);
    assert_eq!((hits[0].start.0, hits[0].end.0), (0, 5));
    Ok(())
}

#[test]
fn prior_extrema_index_resolves_identical_zero_width_tokens_from_the_node()
-> Result<(), DirectTestError> {
    let mut provider = reentrancy_fixture();
    provider.tokens[1].1.span.end = Offset(2);
    provider.tokens.insert(2, provider.tokens[1]);
    let mut plan = token_index_plan();
    plan.first.root.kinds = vec![KindBits(3)];
    plan.first.conditions[0].right = MatchValue::Number(2_i64.into());
    let edge = &mut plan.first.root.edges[0];
    edge.navigation = Navigation::Prior;
    let mut prior = edge.clone();
    prior.target.capture = CaptureMode::Local;
    edge.target.edges.push(prior);
    let mut only_identity = plan.clone();
    only_identity.first.conditions.clear();
    let projected =
        harness::run_fixture_plans(&provider, &[], &[only_identity], "identity.txt", b"x   y")?;
    assert_eq!(projected.len(), 1);
    let hits = harness::run_fixture_plans(&provider, &[], &[plan], "ordinal.txt", b"x   y")?;
    assert_eq!(hits.len(), 1);
    assert_eq!((hits[0].start.0, hits[0].end.0), (2, 2));
    Ok(())
}

#[test]
fn prior_extrema_token_group_and_join_read_the_unfiltered_index() -> Result<(), DirectTestError> {
    let mut group = token_index_plan();
    group.first.root.kinds = vec![KindBits(3)];
    let edge = &mut group.first.root.edges[0];
    edge.navigation = Navigation::Prior;
    edge.target
        .tests
        .push(StructuralTest::Capture(WordText::from("([+])")));

    let mut joined = group.clone();
    joined.first.conditions.clear();
    joined.first.root.capture = CaptureMode::Project;
    let witness = &mut joined.first.root.edges[0].target;
    witness.capture = CaptureMode::Local;
    witness.tests = vec![StructuralTest::Join {
        other_slot: Count(0),
        other_prop: MatchProperty::FieldIndex,
        self_prop: MatchProperty::FieldIndex,
        comparison: Comparison::Greater,
    }];
    let hits = harness::run_fixture_plans(
        &reentrancy_fixture(),
        &[],
        &[group, joined],
        "ordinal.txt",
        b"x + y",
    )?;
    let mut spans = hits
        .iter()
        .map(|hit| (hit.rule.0, hit.start.0, hit.end.0))
        .collect::<Vec<_>>();
    spans.sort_unstable();
    assert_eq!(spans, vec![(0, 2, 3), (1, 4, 5)]);
    Ok(())
}
