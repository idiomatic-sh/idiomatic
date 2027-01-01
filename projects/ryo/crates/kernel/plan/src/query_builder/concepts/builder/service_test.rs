//! Contract and regression proofs for the internal `builder` sub-concept.

use super::factory;
use super::interface::BuilderServicePort;
use crate::compare_plan::concepts::compare_lowerer;
use crate::compare_plan::types::StageOneMatch;
use crate::pattern_lower;
use crate::pattern_plan::concepts::pattern_lowerer;
use crate::pattern_plan::types::{
    BoundPathQuery, CaptureMode, EdgeKey, MatchValue, StructuralTest,
};
use crate::query_builder::errors::QueryBuildError;
use crate::query_builder::schema::{
    AutoAnchor, CaptureBinding, ContextEdge, EmitExtent, MatchQueryStage, MultiQuerySpec,
    QueryClause, QueryEdgeKeySpec, QuerySpec, RuleArm,
};
use crate::query_builder::schema::{
    CompareBindingSpec, CompareClauseSpec, ComparePredSpec, CompareValueExpr, ExtractClauseSpec,
    ExtractColumnSpec,
};
use crate::query_builder::types::FactSeries;
use crate::query_builder::types::WrapperBranch;
use crate::query_builder::types::{
    BranchCount, ContextAxis, ContextPath, FactComparison, FactCondition, FactExpr, FactProperty,
    NodeTest,
};
use crate::query_builder::types::{
    FactInlineTest, OrderComparison, RepeatCount, SuppressionPolicy,
};
use crate::query_builder::types::{
    FlowOccurrence, FlowSelection, FlowSelector, FlowStepOperator, PathQuery,
};
use instrumentation::Off;
use ryo_relations::description::schema::FlowOperator;
use ryo_relations::description::types::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers, FieldWord,
    FixedName, KindBits, KindVocabulary, KindWord, LanguageName, MultiValuedFields,
    ProviderCapabilities, RawNameNormalization, StringDecodedSource, SyntaxProperty,
    SyntaxPropertyMask,
};
use ryo_relations::table::types::Count;

fn make_core() -> impl BuilderServicePort {
    let pat = pattern_lower::factory::new(pattern_lowerer::factory::new(Off), Off);
    let cmp = compare_lowerer::factory::new(Off);
    factory::new(pat, cmp, Off)
}

fn sample_vocab() -> (KindVocabulary, Count) {
    let vocab = KindVocabulary {
        grammar: Vec::new(),
        roots: vec![KindWord::from(String::from("module"))],
        language: LanguageName::from(String::from("unit")),
        kinds: vec![
            KindWord::from(String::from("module")),
            KindWord::from(String::from("binary_expr")),
            KindWord::from(String::from("ident")),
            KindWord::from(String::from("comment")),
        ],
        fields: vec![
            FieldWord::from(String::from("left")),
            FieldWord::from(String::from("right")),
            FieldWord::from(String::from("op")),
        ],
        fixed: vec![
            FixedName::from(String::from("==")),
            FixedName::from(String::from("!=")),
        ],
    };
    (vocab, Count(3_usize))
}

fn full_caps() -> ProviderCapabilities {
    ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL,
        token_properties: SyntaxPropertyMask::ALL,
        static_name_raw_bytes: RawNameNormalization::Normalized,
        string_decoded_source: StringDecodedSource::LocalSpan,
        multi_valued_fields: MultiValuedFields::EMPTY,
        escape_introducers: EscapeIntroducers::None,
        binding_target_source: BindingTargetSource::MayBeSynthetic,
        scoped_directives: DirectiveSupport::ScopedAttributes,
        binding_root_axis: BindingRootSupport::Supported,
    }
}

fn emit_arm(clause: QueryClause, primary: &str) -> RuleArm {
    RuleArm::Emit {
        clause,
        primary: primary.into(),
        extent: EmitExtent::Primary,
        suppression: SuppressionPolicy::None,
    }
}

fn named_node(kind: &str, bind: &str) -> AutoAnchor {
    let mut node = AutoAnchor::kind(kind);
    node.auto_bind = CaptureBinding::Named(bind.into());
    node
}

fn named_token(kind: &str, bind: &str) -> AutoAnchor {
    let mut tok = AutoAnchor::kind(kind);
    tok.auto_bind = CaptureBinding::Named(bind.into());
    tok
}

/// Shared contract checker verifying all `BuilderServicePort` operations.
fn check(service: &impl BuilderServicePort) {
    let (vocab, node_count) = sample_vocab();
    let caps = full_caps();
    let spec = QuerySpec::of(emit_arm(
        QueryClause::matching(named_node("ident", "x")),
        "x",
    ));
    let plan = service
        .build_match(&spec, &vocab, node_count, caps)
        .expect("core lowers minimal node query");
    assert_eq!(plan.alternatives.len(), 0_usize);
    assert_eq!(plan.first.root.capture, CaptureMode::Project);

    let pack_plans = service
        .build_match_pack(std::slice::from_ref(&spec), &vocab, node_count, caps)
        .expect("core lowers minimal match pack")
        .0;
    assert_eq!(pack_plans.len(), 1_usize);
    assert_eq!(pack_plans[0], plan);

    let multi = MultiQuerySpec {
        match_query: MatchQueryStage::Present(spec),
        ..MultiQuerySpec::empty()
    };
    let qplan = service
        .build_query(&multi, &vocab, node_count, &[], caps)
        .expect("core lowers minimal multi query");
    assert!(matches!(qplan.match_plan, StageOneMatch::Present(_)));
    assert_eq!(qplan.extract_plan.clauses.len(), 0_usize);
    assert_eq!(qplan.compare_plan.clauses.len(), 0_usize);

    let qpack = service
        .build_query_pack(&[multi], &vocab, node_count, &[], caps)
        .expect("core lowers minimal multi pack")
        .0;
    assert_eq!(qpack.len(), 1_usize);
    assert_eq!(qpack[0], qplan);
}

#[test]
fn core_builds_minimal_node_and_multi_query() {
    let core = make_core();
    check(&core);
}

#[test]
fn sorts_and_deduplicates_ancestor_and_child_count_kind_sets() {
    let (vocab, node_count) = sample_vocab();
    let core = make_core();
    let spec = QuerySpec::of(emit_arm(
        QueryClause {
            conditions: vec![
                FactCondition::gt(
                    FactExpr::AncestorCount(
                        "n".into(),
                        vec![
                            "ident".into(),
                            "module".into(),
                            "binary_expr".into(),
                            "ident".into(),
                        ],
                    ),
                    FactExpr::int(0_i64),
                ),
                FactCondition::gt(
                    FactExpr::ChildCount(
                        "n".into(),
                        vec!["ident".into(), "module".into(), "ident".into()],
                    ),
                    FactExpr::int(0_i64),
                ),
            ],
            ..QueryClause::matching(named_node("ident", "n"))
        },
        "n",
    ));
    let plan = core
        .build_match(&spec, &vocab, node_count, full_caps())
        .expect("unsorted AncestorCount and ChildCount lower cleanly");
    assert_eq!(
        plan.first.conditions[0].left,
        MatchValue::AncestorCount(Count::ZERO, vec![KindBits(0), KindBits(1), KindBits(2)])
    );
    assert_eq!(
        plan.first.conditions[1].left,
        MatchValue::ChildCount(Count::ZERO, vec![KindBits(0), KindBits(2)])
    );
}

#[test]
fn cfg_flow_selector_preserves_multiplicity_and_rejects_duplicate_step_index() {
    let (vocab, node_count) = sample_vocab();
    let caps = full_caps();
    let core = make_core();

    let repeated_steps = QuerySpec::of(emit_arm(
        QueryClause {
            conditions: vec![FactCondition::eq(
                FactExpr::Path(PathQuery::Count {
                    test: FlowOccurrence::Present,
                    selectors: vec![FlowSelector {
                        selector_kinds: vec![
                            "binary_expr".into(),
                            "binary_expr".into(),
                            "ident".into(),
                        ],
                        selector_operators: vec![FlowStepOperator {
                            step_index: 1_usize.into(),
                            operator: FlowOperator::Absent,
                        }],
                        selector_mode: FlowSelection::All,
                    }],
                }),
                FactExpr::int(1_i64),
            )],
            ..QueryClause::matching(named_node("binary_expr", "n"))
        },
        "n",
    ));
    let plan = core
        .build_match(&repeated_steps, &vocab, node_count, caps)
        .expect("repeated CFG selector kinds are preserved");
    let MatchValue::Path(BoundPathQuery::Count(_, selectors)) = &plan.first.conditions[0].left
    else {
        panic!("expected BoundPathQuery::Count");
    };
    assert_eq!(
        selectors[0].kinds,
        vec![KindBits(1), KindBits(1), KindBits(2)]
    );

    let duplicate_step_op = QuerySpec::of(emit_arm(
        QueryClause {
            conditions: vec![FactCondition::eq(
                FactExpr::Path(PathQuery::Count {
                    test: FlowOccurrence::Present,
                    selectors: vec![FlowSelector {
                        selector_kinds: vec!["binary_expr".into(), "ident".into()],
                        selector_operators: vec![
                            FlowStepOperator {
                                step_index: 0_usize.into(),
                                operator: FlowOperator::Absent,
                            },
                            FlowStepOperator {
                                step_index: 0_usize.into(),
                                operator: FlowOperator::Absent,
                            },
                        ],
                        selector_mode: FlowSelection::All,
                    }],
                }),
                FactExpr::int(1_i64),
            )],
            ..QueryClause::matching(named_node("binary_expr", "n"))
        },
        "n",
    ));
    assert_eq!(
        core.build_match(&duplicate_step_op, &vocab, node_count, caps),
        Err(QueryBuildError::InvalidExpression)
    );
}

#[test]
fn preallocates_through_any_wrapper_branch_join_refs() {
    let (vocab, node_count) = sample_vocab();
    let core = make_core();
    let mut wrapper_edge = ContextEdge::direct(ContextAxis::Child, AutoAnchor::kind("ident"));
    wrapper_edge.path = ContextPath::ThroughAny(vec![WrapperBranch {
        wrapper_tests: vec![NodeTest::Join {
            other: "r".into(),
            other_prop: FactProperty::Text,
            self_prop: FactProperty::Text,
            comparison: OrderComparison::Equal,
        }],
        ..WrapperBranch::field("binary_expr", "left")
    }]);

    let mut root = named_node("binary_expr", "root");
    root.auto_edges = vec![
        ContextEdge::direct(ContextAxis::Field("left".into()), named_node("ident", "r")),
        wrapper_edge,
    ];
    let spec = QuerySpec::of(emit_arm(QueryClause::matching(root), "root"));
    let plan = core
        .build_match(&spec, &vocab, node_count, full_caps())
        .expect("ThroughAny wrapper branch NodeTest::Join preallocates capture slot");
    assert_eq!(plan.first.root.edges.len(), 2_usize);
}

#[test]
fn allows_keyed_scoped_edges_and_internal_inline_joins() {
    let (vocab, node_count) = sample_vocab();
    let caps = full_caps();
    let core = make_core();

    for (axis, seal) in [
        (ContextAxis::Before, BranchCount::Absent),
        (
            ContextAxis::After,
            BranchCount::Count(RepeatCount::from(2_usize)),
        ),
        (
            ContextAxis::After,
            BranchCount::MoreThan(RepeatCount::from(1_usize)),
        ),
    ] {
        let mut keyed = ContextEdge::direct(axis, named_node("ident", "_k0"));
        keyed.seal = seal;
        keyed.key = QueryEdgeKeySpec::By {
            sibling: "_k0".into(),
            owner: "f".into(),
            property: FactProperty::Fact(SyntaxProperty::StaticName),
        };
        let mut root = named_node("ident", "f");
        root.auto_edges = vec![keyed];
        let plan = core
            .build_match(
                &QuerySpec::of(emit_arm(QueryClause::matching(root), "f")),
                &vocab,
                node_count,
                caps,
            )
            .expect("keyed scoped edge lowers cleanly");
        assert!(matches!(
            plan.first.root.edges[0].key,
            EdgeKey::Equal { .. }
        ));
        assert!(matches!(
            plan.first.root.edges[0].target.capture,
            CaptureMode::KeyOnly(_)
        ));
    }

    let mut inner_child = AutoAnchor::kind("ident");
    inner_child.auto_tests = vec![NodeTest::Join {
        other: "inner_a".into(),
        other_prop: FactProperty::Text,
        self_prop: FactProperty::Text,
        comparison: OrderComparison::Equal,
    }];
    let mut inner_parent = named_node("binary_expr", "inner_a");
    inner_parent.auto_edges = vec![ContextEdge::direct(
        ContextAxis::Field("left".into()),
        inner_child,
    )];
    let mut absent_with_join = ContextEdge::direct(ContextAxis::Child, inner_parent);
    absent_with_join.seal = BranchCount::Absent;
    let mut root_join = named_node("module", "m");
    root_join.auto_edges = vec![absent_with_join];
    let join_plan = core
        .build_match(
            &QuerySpec::of(emit_arm(QueryClause::matching(root_join), "m")),
            &vocab,
            node_count,
            caps,
        )
        .expect("internal inline Join inside Absent lowers cleanly");
    assert_eq!(join_plan.first.root.edges.len(), 1_usize);
}

#[test]
fn rejects_leaked_scoped_captures_and_invalid_key_by_scoping() {
    let (vocab, node_count) = sample_vocab();
    let caps = full_caps();
    let core = make_core();

    let mut leaked_edge = ContextEdge::direct(ContextAxis::Child, named_node("ident", "leaked"));
    leaked_edge.seal = BranchCount::Absent;
    let mut leaked_root = named_node("module", "m");
    leaked_root.auto_edges = vec![leaked_edge];
    let leaked_spec = QuerySpec::of(emit_arm(
        QueryClause {
            conditions: vec![FactCondition::eq(
                FactExpr::text_of("leaked"),
                FactExpr::literal("x"),
            )],
            ..QueryClause::matching(leaked_root)
        },
        "m",
    ));
    assert!(matches!(
        core.build_match(&leaked_spec, &vocab, node_count, caps),
        Err(QueryBuildError::UnboundCapture(_))
    ));

    let mut swapped_edge = ContextEdge::direct(ContextAxis::After, named_node("ident", "sib"));
    swapped_edge.key = QueryEdgeKeySpec::By {
        sibling: "f".into(),
        owner: "sib".into(),
        property: FactProperty::Text,
    };
    let mut swapped_root = named_node("ident", "f");
    swapped_root.auto_edges = vec![swapped_edge];
    assert!(matches!(
        core.build_match(
            &QuerySpec::of(emit_arm(QueryClause::matching(swapped_root), "f")),
            &vocab,
            node_count,
            caps,
        ),
        Err(QueryBuildError::UnboundCapture(_))
    ));

    let mut self_key_edge = ContextEdge::direct(ContextAxis::After, named_node("ident", "sib"));
    self_key_edge.key = QueryEdgeKeySpec::By {
        sibling: "f".into(),
        owner: "f".into(),
        property: FactProperty::Text,
    };
    let mut self_key_root = named_node("ident", "f");
    self_key_root.auto_edges = vec![self_key_edge];
    assert_eq!(
        core.build_match(
            &QuerySpec::of(emit_arm(QueryClause::matching(self_key_root), "f")),
            &vocab,
            node_count,
            caps,
        ),
        Err(QueryBuildError::InvalidStructure)
    );

    let mut bad_sib_edge = ContextEdge::direct(ContextAxis::After, AutoAnchor::kind("ident"));
    bad_sib_edge.key = QueryEdgeKeySpec::By {
        sibling: "later".into(),
        owner: "f".into(),
        property: FactProperty::Text,
    };
    let mut bad_sib_root = named_node("ident", "f");
    bad_sib_root.auto_edges = vec![
        bad_sib_edge,
        ContextEdge::direct(ContextAxis::Child, named_node("ident", "later")),
    ];
    assert!(matches!(
        core.build_match(
            &QuerySpec::of(emit_arm(QueryClause::matching(bad_sib_root), "f")),
            &vocab,
            node_count,
            caps,
        ),
        Err(QueryBuildError::UnboundCapture(_))
    ));
}

#[test]
fn allows_stage2_tuple_ordering_empty_sets_and_rejects_empty_multi() {
    let (vocab, node_count) = sample_vocab();
    let caps = full_caps();
    let core = make_core();

    let extract_defs = ExtractClauseSpec {
        clause: QueryClause::matching(named_node("ident", "n")),
        primary: CaptureBinding::Anonymous,
        extent: EmitExtent::Primary,
        relation: "defs".into(),
        columns: vec![
            ExtractColumnSpec::scalar("name", FactExpr::text_of("n")),
            ExtractColumnSpec::scalar("line", FactExpr::read("n", FactProperty::Line)),
            ExtractColumnSpec::span("loc", "n"),
        ],
        suppression: SuppressionPolicy::None,
    };

    let tuple_order_clause = CompareClauseSpec::clause(
        vec![
            CompareBindingSpec::bind("a", "defs"),
            CompareBindingSpec::bind("b", "defs"),
        ],
        ComparePredSpec::conjunction(
            ComparePredSpec::eq(
                CompareValueExpr::col("a", "name"),
                CompareValueExpr::col("b", "name"),
            ),
            ComparePredSpec::Compare {
                left: CompareValueExpr::Tuple(vec![
                    CompareValueExpr::col("a", "name"),
                    CompareValueExpr::col("a", "line"),
                ]),
                comparison: FactComparison::Less,
                right: CompareValueExpr::Tuple(vec![
                    CompareValueExpr::col("b", "name"),
                    CompareValueExpr::col("b", "line"),
                ]),
            },
        ),
        "a",
        "loc",
    );
    let empty_sets_clause = CompareClauseSpec::clause(
        vec![CompareBindingSpec::bind("a", "defs")],
        ComparePredSpec::conjunction(
            ComparePredSpec::Compare {
                left: CompareValueExpr::col("a", "name"),
                comparison: FactComparison::In,
                right: CompareValueExpr::TextSet(Vec::new()),
            },
            ComparePredSpec::Compare {
                left: CompareValueExpr::col("a", "line"),
                comparison: FactComparison::NotIn,
                right: CompareValueExpr::NumberSet(Vec::new()),
            },
        ),
        "a",
        "loc",
    );
    let valid_multi = MultiQuerySpec {
        extracts: vec![extract_defs],
        compares: vec![tuple_order_clause, empty_sets_clause],
        ..MultiQuerySpec::empty()
    };
    let plan = core
        .build_query(&valid_multi, &vocab, node_count, &[], caps)
        .expect("Stage-2 tuple ordering and empty TextSet/NumberSet build cleanly");
    assert_eq!(plan.compare_plan.clauses.len(), 2_usize);

    assert_eq!(
        core.build_query(&MultiQuerySpec::empty(), &vocab, node_count, &[], caps),
        Err(QueryBuildError::MissingEmitArm)
    );
}

#[test]
fn separates_set_domains_from_scalars_and_checks_series_operands() {
    let (vocab, node_count) = sample_vocab();
    let caps = full_caps();
    let core = make_core();

    let stage1_bad = [
        FactCondition::eq(FactExpr::text_of("n"), FactExpr::text_set(["a"])),
        FactCondition::eq(
            FactExpr::Tuple(vec![FactExpr::text_of("n"), FactExpr::text_set(["a"])]),
            FactExpr::Tuple(vec![FactExpr::literal("a"), FactExpr::literal("b")]),
        ),
        FactCondition::comparing(
            FactExpr::Tuple(vec![
                FactExpr::text_of("n"),
                FactExpr::read("n", FactProperty::Line),
            ]),
            FactComparison::In,
            FactExpr::TupleSet(vec![vec!["a".into(), "1".into()]]),
        ),
        FactCondition::gt(
            FactExpr::maximum(FactSeries::Difference(
                Box::new(FactSeries::Value(Box::new(FactExpr::text_of("n")))),
                Box::new(FactSeries::Start("n".into())),
            )),
            FactExpr::int(0_i64),
        ),
        FactCondition::gt(
            FactExpr::maximum(FactSeries::PriorMax(
                Box::new(FactSeries::Value(Box::new(FactExpr::text_of("n")))),
                Box::new(FactSeries::Start("n".into())),
            )),
            FactExpr::int(0_i64),
        ),
    ];
    for cond in stage1_bad {
        let bad = QuerySpec::of(emit_arm(
            QueryClause {
                conditions: vec![cond],
                ..QueryClause::matching(named_node("ident", "n"))
            },
            "n",
        ));
        assert_eq!(
            core.build_match(&bad, &vocab, node_count, caps),
            Err(QueryBuildError::InvalidExpression)
        );
    }

    let extract_defs = ExtractClauseSpec {
        clause: QueryClause::matching(named_node("ident", "n")),
        primary: CaptureBinding::Anonymous,
        extent: EmitExtent::Primary,
        relation: "defs".into(),
        columns: vec![
            ExtractColumnSpec::scalar("name", FactExpr::text_of("n")),
            ExtractColumnSpec::scalar("line", FactExpr::read("n", FactProperty::Line)),
            ExtractColumnSpec::span("loc", "n"),
        ],
        suppression: SuppressionPolicy::None,
    };
    let stage2_bad = [
        ComparePredSpec::eq(
            CompareValueExpr::col("a", "name"),
            CompareValueExpr::TextSet(vec!["x".into()]),
        ),
        ComparePredSpec::eq(
            CompareValueExpr::col("a", "line"),
            CompareValueExpr::NumberSet(vec![1_i64.into()]),
        ),
        ComparePredSpec::eq(
            CompareValueExpr::Tuple(vec![
                CompareValueExpr::col("a", "name"),
                CompareValueExpr::TextSet(vec!["x".into()]),
            ]),
            CompareValueExpr::Tuple(vec![
                CompareValueExpr::text("a"),
                CompareValueExpr::text("b"),
            ]),
        ),
        ComparePredSpec::Compare {
            left: CompareValueExpr::Tuple(vec![
                CompareValueExpr::col("a", "name"),
                CompareValueExpr::col("a", "line"),
            ]),
            comparison: FactComparison::In,
            right: CompareValueExpr::TupleSet(vec![vec!["a".into(), "1".into()]]),
        },
    ];
    for pred in stage2_bad {
        let bad_multi = MultiQuerySpec {
            extracts: vec![extract_defs.clone()],
            compares: vec![CompareClauseSpec::clause(
                vec![CompareBindingSpec::bind("a", "defs")],
                pred,
                "a",
                "loc",
            )],
            ..MultiQuerySpec::empty()
        };
        assert_eq!(
            core.build_query(&bad_multi, &vocab, node_count, &[], caps),
            Err(QueryBuildError::InvalidExpression)
        );
    }
}

#[test]
fn validates_inline_join_domains_for_nodes_and_tokens() {
    let (vocab, node_count) = sample_vocab();
    let caps = full_caps();
    let core = make_core();

    for (other_prop, self_prop, cmp) in [
        (
            FactProperty::Text,
            FactProperty::Line,
            OrderComparison::Equal,
        ),
        (
            FactProperty::Fact(SyntaxProperty::ExpressionKey),
            FactProperty::Fact(SyntaxProperty::ExpressionKey),
            OrderComparison::Less,
        ),
    ] {
        let mut child = AutoAnchor::kind("ident");
        child.auto_tests = vec![NodeTest::Join {
            other: "r".into(),
            other_prop,
            self_prop,
            comparison: cmp,
        }];
        let mut root = named_node("binary_expr", "r");
        root.auto_edges = vec![ContextEdge::direct(
            ContextAxis::Field("left".into()),
            child,
        )];
        assert_eq!(
            core.build_match(
                &QuerySpec::of(emit_arm(QueryClause::matching(root), "r")),
                &vocab,
                node_count,
                caps,
            ),
            Err(QueryBuildError::InvalidExpression)
        );
    }

    let mut bad_tok = AutoAnchor::kind("comment");
    bad_tok.auto_tests = vec![NodeTest::Join {
        other: "r".into(),
        other_prop: FactProperty::Text,
        self_prop: FactProperty::Start,
        comparison: OrderComparison::Equal,
    }];
    let mut tok_root = named_node("binary_expr", "r");
    tok_root.auto_edges = vec![ContextEdge::direct(ContextAxis::Child, bad_tok)];
    assert_eq!(
        core.build_match(
            &QuerySpec::of(emit_arm(QueryClause::matching(tok_root), "r")),
            &vocab,
            node_count,
            caps,
        ),
        Err(QueryBuildError::InvalidExpression)
    );
}

#[test]
fn verifies_directive_hir_op_tag_ordering_ends_with_concat_and_node_tag() {
    let (vocab, node_count) = sample_vocab();
    let caps = full_caps();
    let core = make_core();

    for bad_dir in ["(?P<action>disable)", "(?P<same>x)|y", "(?P<same>x)?"] {
        let spec = QuerySpec::of(RuleArm::Emit {
            clause: QueryClause::matching(named_node("ident", "n")),
            primary: "n".into(),
            extent: EmitExtent::Primary,
            suppression: SuppressionPolicy::comments(["R1"], bad_dir, "(?P<name>[A-Z]+)"),
        });
        assert_eq!(
            core.build_match(&spec, &vocab, node_count, caps),
            Err(QueryBuildError::InvalidDirectiveGrammar)
        );
    }
    let alt_dir = QuerySpec::of(RuleArm::Emit {
        clause: QueryClause::matching(named_node("ident", "n")),
        primary: "n".into(),
        extent: EmitExtent::Primary,
        suppression: SuppressionPolicy::comments(
            ["R1"],
            "(?P<same>same)|(?P<next>next)",
            "(?P<name>[A-Z]+)",
        ),
    });
    let alt_plan = core
        .build_match(&alt_dir, &vocab, node_count, caps)
        .expect("alternation capturing action on all branches succeeds");
    assert_eq!(alt_plan.alternatives.len(), 0_usize);

    let mut op_root = named_node("binary_expr", "b");
    op_root.auto_tests = vec![NodeTest::Fact(FactInlineTest::text(
        SyntaxProperty::StaticName,
        OrderComparison::Equal,
        "add",
    ))];
    op_root.auto_edges = vec![ContextEdge::direct(
        ContextAxis::Field("op".into()),
        AutoAnchor::kind("comment"),
    )];
    let op_plan = core
        .build_match(
            &QuerySpec::of(emit_arm(QueryClause::matching(op_root), "b")),
            &vocab,
            node_count,
            caps,
        )
        .expect("op edge specializes to front-tier Tag test");
    assert!(matches!(
        op_plan.first.root.tests.first(),
        Some(StructuralTest::Tag(_))
    ));

    let ends_with_concat = QuerySpec::of(emit_arm(
        QueryClause {
            conditions: vec![FactCondition::comparing(
                FactExpr::text_of("n"),
                FactComparison::EndsWith,
                FactExpr::Concat(
                    Box::new(FactExpr::literal("/")),
                    Box::new(FactExpr::text_of("n")),
                ),
            )],
            ..QueryClause::matching(named_node("ident", "n"))
        },
        "n",
    ));
    let ends_plan = core
        .build_match(&ends_with_concat, &vocab, node_count, caps)
        .expect("EndsWith accepts dynamic Text Concat RHS");
    assert_eq!(ends_plan.first.conditions.len(), 1_usize);

    let mut node_tag_root = named_node("binary_expr", "b");
    node_tag_root.auto_tests = vec![NodeTest::Tag(vec!["ident".into(), "binary_expr".into()])];
    let node_tag_plan = core
        .build_match(
            &QuerySpec::of(emit_arm(QueryClause::matching(node_tag_root), "b")),
            &vocab,
            node_count,
            caps,
        )
        .expect("NodeTest::Tag resolves AST Node kinds cleanly");
    assert_eq!(
        node_tag_plan.first.root.tests,
        vec![StructuralTest::Tag(vec![KindBits(1), KindBits(2)])]
    );
}

#[test]
fn validates_extract_column_regex_targets_token_props_and_collections() {
    let (vocab, node_count) = sample_vocab();
    let caps = full_caps();
    let core = make_core();

    let bad_regex_extract = MultiQuerySpec {
        extracts: vec![ExtractClauseSpec {
            clause: QueryClause::matching(named_token("comment", "t")),
            primary: CaptureBinding::Anonymous,
            extent: EmitExtent::Primary,
            relation: "r".into(),
            columns: vec![ExtractColumnSpec::scalar(
                "c",
                FactExpr::CountMatches(Box::new(FactExpr::text_of("t")), "[unclosed".into()),
            )],
            suppression: SuppressionPolicy::None,
        }],
        ..MultiQuerySpec::empty()
    };
    assert_eq!(
        core.build_query(&bad_regex_extract, &vocab, node_count, &[], caps),
        Err(QueryBuildError::InvalidPattern)
    );

    let ast_node_regex_extract = MultiQuerySpec {
        extracts: vec![ExtractClauseSpec {
            clause: QueryClause::matching(named_node("ident", "n")),
            primary: CaptureBinding::Anonymous,
            extent: EmitExtent::Primary,
            relation: "r".into(),
            columns: vec![ExtractColumnSpec::scalar(
                "c",
                FactExpr::CountMatches(Box::new(FactExpr::text_of("n")), "foo".into()),
            )],
            suppression: SuppressionPolicy::None,
        }],
        ..MultiQuerySpec::empty()
    };
    assert_eq!(
        core.build_query(&ast_node_regex_extract, &vocab, node_count, &[], caps),
        Err(QueryBuildError::InvalidPattern)
    );

    let tok_regex_extract = MultiQuerySpec {
        extracts: vec![ExtractClauseSpec {
            clause: QueryClause::matching(named_token("comment", "t")),
            primary: CaptureBinding::Anonymous,
            extent: EmitExtent::Primary,
            relation: "r".into(),
            columns: vec![ExtractColumnSpec::scalar(
                "c",
                FactExpr::CountMatches(Box::new(FactExpr::text_of("t")), "TODO".into()),
            )],
            suppression: SuppressionPolicy::None,
        }],
        ..MultiQuerySpec::empty()
    };
    let tok_ok = core
        .build_query(&tok_regex_extract, &vocab, node_count, &[], caps)
        .expect("lexical token CountMatches in extract column builds cleanly");
    assert_eq!(tok_ok.extract_plan.clauses.len(), 1_usize);

    let mut no_tok_caps = full_caps();
    no_tok_caps.token_properties = SyntaxPropertyMask::EMPTY;
    let tok_prop_extract = MultiQuerySpec {
        extracts: vec![ExtractClauseSpec {
            clause: QueryClause::matching(named_token("comment", "t")),
            primary: CaptureBinding::Anonymous,
            extent: EmitExtent::Primary,
            relation: "r".into(),
            columns: vec![ExtractColumnSpec::scalar(
                "s",
                FactExpr::fact("t", SyntaxProperty::StringDecoded),
            )],
            suppression: SuppressionPolicy::None,
        }],
        ..MultiQuerySpec::empty()
    };
    assert_eq!(
        core.build_query(&tok_prop_extract, &vocab, node_count, &[], no_tok_caps),
        Err(QueryBuildError::UnsupportedProperty(
            SyntaxProperty::StringDecoded
        ))
    );

    let unexpanded_coll = MultiQuerySpec {
        extracts: vec![ExtractClauseSpec {
            clause: QueryClause::matching(named_node("ident", "n")),
            primary: CaptureBinding::Anonymous,
            extent: EmitExtent::Primary,
            relation: "r".into(),
            columns: vec![ExtractColumnSpec::scalar(
                "d",
                FactExpr::fact("n", SyntaxProperty::DecorationItem),
            )],
            suppression: SuppressionPolicy::None,
        }],
        ..MultiQuerySpec::empty()
    };
    assert_eq!(
        core.build_query(&unexpanded_coll, &vocab, node_count, &[], caps),
        Err(QueryBuildError::InvalidExpression)
    );

    let expanded_coll = MultiQuerySpec {
        extracts: vec![ExtractClauseSpec {
            clause: QueryClause {
                conditions: vec![FactCondition::eq(
                    FactExpr::fact("n", SyntaxProperty::DecorationItem),
                    FactExpr::literal("deprecated"),
                )],
                ..QueryClause::matching(named_node("ident", "n"))
            },
            primary: CaptureBinding::Anonymous,
            extent: EmitExtent::Primary,
            relation: "r".into(),
            columns: vec![ExtractColumnSpec::scalar(
                "d",
                FactExpr::fact("n", SyntaxProperty::DecorationItem),
            )],
            suppression: SuppressionPolicy::None,
        }],
        ..MultiQuerySpec::empty()
    };
    let expanded_ok = core
        .build_query(&expanded_coll, &vocab, node_count, &[], caps)
        .expect("expanded collection property in extract column builds cleanly");
    assert_eq!(expanded_ok.extract_plan.clauses.len(), 1_usize);
}

#[test]
fn perf_gates_reject_forbidden_shapes_and_allow_safe_forms() {
    let (vocab, node_count) = sample_vocab();
    let caps = full_caps();
    let core = make_core();

    // Gate 1: ExceptRootForbidden (reject on Auto root; allow on nested edge).
    let mut except_auto = AutoAnchor::except(["module"]);
    except_auto.auto_bind = CaptureBinding::Named("a".into());
    assert_eq!(
        core.build_match(
            &QuerySpec::of(emit_arm(QueryClause::matching(except_auto), "a")),
            &vocab,
            node_count,
            caps,
        ),
        Err(QueryBuildError::ExceptRootForbidden)
    );
    let mut nested_except = named_node("binary_expr", "b");
    nested_except.auto_edges = vec![ContextEdge::direct(
        ContextAxis::Child,
        AutoAnchor::except(["module"]),
    )];
    let _ok = core
        .build_match(
            &QuerySpec::of(emit_arm(QueryClause::matching(nested_except), "b")),
            &vocab,
            node_count,
            caps,
        )
        .expect("nested Except edge is allowed");

    // Gate 2: NearestNestingForbidden (reject Nearest targeting grammar root with Contains; allow non-root Nearest).
    let mut nearest_root_bad = named_node("ident", "i");
    nearest_root_bad.auto_tests = vec![NodeTest::Text("x".into())];
    let mut nearest_mod = AutoAnchor::kind("module");
    nearest_mod.auto_edges = vec![ContextEdge::direct(
        ContextAxis::Contains,
        AutoAnchor::kind("ident"),
    )];
    nearest_root_bad.auto_edges = vec![ContextEdge::direct(ContextAxis::Nearest, nearest_mod)];
    assert_eq!(
        core.build_match(
            &QuerySpec::of(emit_arm(QueryClause::matching(nearest_root_bad), "i")),
            &vocab,
            node_count,
            caps,
        ),
        Err(QueryBuildError::NearestNestingForbidden)
    );
    let mut nearest_safe = named_node("ident", "i");
    nearest_safe.auto_tests = vec![NodeTest::Text("x".into())];
    let mut nearest_expr = AutoAnchor::kind("binary_expr");
    nearest_expr.auto_edges = vec![ContextEdge::direct(
        ContextAxis::Contains,
        AutoAnchor::kind("ident"),
    )];
    nearest_safe.auto_edges = vec![ContextEdge::direct(ContextAxis::Nearest, nearest_expr)];
    let _ok = core
        .build_match(
            &QuerySpec::of(emit_arm(QueryClause::matching(nearest_safe), "i")),
            &vocab,
            node_count,
            caps,
        )
        .expect("selective Nearest targeting non-root with single Contains is allowed");

    // Gate 3: UpThenFanOutForbidden (reject unselective root -> Nearest -> Child; allow selective root).
    let mut up_bad = named_node("ident", "i");
    let mut up_expr = AutoAnchor::kind("binary_expr");
    up_expr.auto_edges = vec![ContextEdge::direct(
        ContextAxis::Child,
        AutoAnchor::kind("ident"),
    )];
    up_bad.auto_edges = vec![ContextEdge::direct(ContextAxis::Nearest, up_expr.clone())];
    assert_eq!(
        core.build_match(
            &QuerySpec::of(emit_arm(QueryClause::matching(up_bad), "i")),
            &vocab,
            node_count,
            caps,
        ),
        Err(QueryBuildError::UpThenFanOutForbidden)
    );
    let mut up_selective = named_node("ident", "i");
    up_selective.auto_tests = vec![NodeTest::Text("target".into())];
    up_selective.auto_edges = vec![ContextEdge::direct(ContextAxis::Nearest, up_expr)];
    let _ok = core
        .build_match(
            &QuerySpec::of(emit_arm(QueryClause::matching(up_selective), "i")),
            &vocab,
            node_count,
            caps,
        )
        .expect("selective root walking Nearest -> Child is allowed");

    // Gate 4: UnkeyedSiblingScanForbidden (reject unkeyed After(Exists); allow keyed After and O(1) boundary Absent).
    let mut unkeyed_sib = named_node("ident", "i");
    unkeyed_sib.auto_edges = vec![ContextEdge::direct(
        ContextAxis::After,
        AutoAnchor::kind("ident"),
    )];
    assert_eq!(
        core.build_match(
            &QuerySpec::of(emit_arm(QueryClause::matching(unkeyed_sib), "i")),
            &vocab,
            node_count,
            caps,
        ),
        Err(QueryBuildError::UnkeyedSiblingScanForbidden)
    );
    let mut boundary_sib = named_node("ident", "i");
    let mut absent_after = ContextEdge::direct(ContextAxis::After, AutoAnchor::any());
    absent_after.seal = BranchCount::Absent;
    boundary_sib.auto_edges = vec![absent_after];
    let _ok = core
        .build_match(
            &QuerySpec::of(emit_arm(QueryClause::matching(boundary_sib), "i")),
            &vocab,
            node_count,
            caps,
        )
        .expect("O(1) boundary no after(*) is allowed");
    let mut keyed_sib = named_node("ident", "i");
    let mut sib_target = named_node("ident", "s");
    sib_target.auto_tests = vec![NodeTest::Join {
        other: "i".into(),
        other_prop: FactProperty::Text,
        self_prop: FactProperty::Text,
        comparison: OrderComparison::Equal,
    }];
    keyed_sib.auto_edges = vec![ContextEdge::direct(ContextAxis::After, sib_target)];
    let _ok = core
        .build_match(
            &QuerySpec::of(emit_arm(QueryClause::matching(keyed_sib), "i")),
            &vocab,
            node_count,
            caps,
        )
        .expect("keyed After sibling scan is allowed");

    // Gate 5: NestedDescendantScanForbidden (reject unkeyed Contains inside unkeyed Contains; allow keyed inner).
    let mut inner_bad = AutoAnchor::kind("binary_expr");
    inner_bad.auto_edges = vec![ContextEdge::direct(
        ContextAxis::Contains,
        AutoAnchor::kind("ident"),
    )];
    let mut nested_bad = named_node("module", "m");
    nested_bad.auto_edges = vec![ContextEdge::direct(ContextAxis::Contains, inner_bad)];
    assert_eq!(
        core.build_match(
            &QuerySpec::of(emit_arm(QueryClause::matching(nested_bad), "m")),
            &vocab,
            node_count,
            caps,
        ),
        Err(QueryBuildError::NestedDescendantScanForbidden)
    );
    let mut keyed_inner_leaf = AutoAnchor::kind("ident");
    keyed_inner_leaf.auto_tests = vec![NodeTest::Join {
        other: "outer".into(),
        other_prop: FactProperty::Fact(SyntaxProperty::StaticName),
        self_prop: FactProperty::Fact(SyntaxProperty::StaticName),
        comparison: OrderComparison::Equal,
    }];
    let mut inner_keyed_expr = named_node("binary_expr", "outer");
    inner_keyed_expr.auto_edges =
        vec![ContextEdge::direct(ContextAxis::Contains, keyed_inner_leaf)];
    let mut nested_ok = named_node("module", "m");
    nested_ok.auto_edges = vec![ContextEdge::direct(ContextAxis::Contains, inner_keyed_expr)];
    let _ok = core
        .build_match(
            &QuerySpec::of(emit_arm(QueryClause::matching(nested_ok), "m")),
            &vocab,
            node_count,
            caps,
        )
        .expect("outer Contains with keyed inner Contains is allowed");

    // Gate 6: UnboundedMultiDescendantForbidden (reject 2 unkeyed Contains on one shape; allow 1 unkeyed + 1 keyed).
    let mut multi_bad = named_node("module", "m");
    multi_bad.auto_edges = vec![
        ContextEdge::direct(ContextAxis::Contains, AutoAnchor::kind("binary_expr")),
        ContextEdge::direct(ContextAxis::Contains, AutoAnchor::kind("ident")),
    ];
    assert_eq!(
        core.build_match(
            &QuerySpec::of(emit_arm(QueryClause::matching(multi_bad), "m")),
            &vocab,
            node_count,
            caps,
        ),
        Err(QueryBuildError::UnboundedMultiDescendantForbidden)
    );
    let mut keyed_second = AutoAnchor::kind("ident");
    keyed_second.auto_tests = vec![NodeTest::Join {
        other: "m".into(),
        other_prop: FactProperty::Fact(SyntaxProperty::StaticName),
        self_prop: FactProperty::Fact(SyntaxProperty::StaticName),
        comparison: OrderComparison::Equal,
    }];
    let mut multi_ok = named_node("module", "m");
    multi_ok.auto_edges = vec![
        ContextEdge::direct(ContextAxis::Contains, AutoAnchor::kind("binary_expr")),
        ContextEdge::direct(ContextAxis::Contains, keyed_second),
    ];
    let _ok = core
        .build_match(
            &QuerySpec::of(emit_arm(QueryClause::matching(multi_ok), "m")),
            &vocab,
            node_count,
            caps,
        )
        .expect("one unkeyed Contains plus one keyed Contains on one shape is allowed");
}
