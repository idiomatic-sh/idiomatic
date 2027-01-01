//! Unit, contract, compile-rejection, and optimizer-parity tests for `QueryBuilderServicePort`.

use super::concepts::builder;
use super::errors::{QueryBuildError, QueryPackBuildError};
use super::factory;
use super::interface::QueryBuilderServicePort;
use super::schema::LineEdgeAxis;
use super::schema::{
    AutoAnchor, CaptureBinding, ContextEdge, EmitExtent, FileAnchor, LineAnchor, LineEdge,
    MatchQueryStage, MultiQuerySpec, QueryClause, QueryEdgeKeySpec, QuerySpec, RuleArm,
};
use super::schema::{
    CompareBindingSpec, CompareClauseSpec, CompareDistinctSpec, CompareEmitFieldSpec,
    ComparePredSpec, CompareValueExpr, ExtractClauseSpec, ExtractColumnSpec,
};
use super::types::EmitBound;
use super::types::WrapperBranch;
use super::types::{
    BranchCount, ContextAxis, ContextPath, FactComparison, FactCondition, FactExpr, FactProperty,
    LexicalTest, NodeTest,
};
use super::types::{
    CaptureName, FactInlineTest, FileFilter, FileFlagFilter, FileTest, LineScope, LiteralText,
    OrderComparison, RegexPattern, RegexPolarity, RepeatCount, SetMembership, SuppressionPolicy,
    SuppressionScope,
};
use super::types::{FactDisjunction, FactSeries};
use crate::compare_plan::concepts::compare_lowerer;
use crate::compare_plan::concepts::compare_lowerer::interface::CompareLowererServicePort;
use crate::compare_plan::concepts::compare_lowerer::types::PatternValidationCache;
use crate::compare_plan::errors::ComparePlanError;
use crate::compare_plan::types::{
    CompareCellType, CompareClause, CompareExpr, RelationColumnSchema, RelationSchema,
    ScalarEquiDir, StageOneMatch,
};
use crate::pattern_lower;
use crate::pattern_lower::interface::PatternLowerServicePort;
use crate::pattern_plan::concepts::pattern_lowerer;
use crate::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, MatchClause, MatchCondition, MatchElement,
    MatchExtent, MatchProperty, MatchValue, Navigation, PatternFault, Seal, SlotNames,
    StructuralMatch, StructuralTest,
};
use instrumentation::Off;
use ryo_relations::description::types::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers, FieldCode,
    FieldWord, FixedName, KindBits, KindVocabulary, KindWord, LanguageName, MultiValuedFields,
    ProviderCapabilities, RawNameNormalization, StringDecodedSource, SyntaxProperty,
    SyntaxPropertyMask, WordText,
};
use ryo_relations::table::types::Count;
use std::thread::Builder;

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

fn full_capabilities() -> ProviderCapabilities {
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

fn make_builder() -> impl QueryBuilderServicePort {
    let pat = pattern_lower::factory::new(pattern_lowerer::factory::new(Off), Off);
    let cmp = compare_lowerer::factory::new(Off);
    let core = builder::factory::new(pat, cmp, Off);
    factory::new(core, Off)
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

/// Shared contract checker verifying all `QueryBuilderServicePort` operations.
fn check(service: &impl QueryBuilderServicePort) {
    let (vocab, node_count) = sample_vocab();
    let caps = full_capabilities();
    let spec = QuerySpec::of(emit_arm(
        QueryClause::matching(named_node("ident", "x")),
        "x",
    ));
    let plan = service
        .build_match(&spec, &vocab, node_count, caps)
        .expect("contract check lowers match spec");
    assert_eq!(plan.first.root.capture, CaptureMode::Project);
    assert!(plan.alternatives.is_empty());

    let pack_plans = service
        .build_match_pack(std::slice::from_ref(&spec), &vocab, node_count, caps)
        .expect("contract check lowers match pack")
        .0;
    assert_eq!(pack_plans.len(), 1_usize);
    assert_eq!(pack_plans[0], plan);

    let multi = MultiQuerySpec {
        match_query: MatchQueryStage::Present(spec),
        ..MultiQuerySpec::empty()
    };
    let qplan = service
        .build_query(&multi, &vocab, node_count, &[], caps)
        .expect("contract check lowers multi spec");
    assert!(matches!(qplan.match_plan, StageOneMatch::Present(_)));
    assert!(qplan.extract_plan.clauses.is_empty());
    assert!(qplan.compare_plan.clauses.is_empty());

    let qpack = service
        .build_query_pack(&[multi], &vocab, node_count, &[], caps)
        .expect("contract check lowers multi pack")
        .0;
    assert_eq!(qpack.len(), 1_usize);
    assert_eq!(qpack[0], qplan);
}

#[test]
fn contract_checker_verifies_query_builder_service() {
    let builder = make_builder();
    check(&builder);
}

#[test]
fn builds_canonical_binary_expr_match_plan() {
    let (vocab, node_count) = sample_vocab();
    let caps = full_capabilities();
    let builder = make_builder();

    let root = CaptureName::from("root");
    let left = CaptureName::from("left");
    let right = CaptureName::from("right");

    let mut left_node = AutoAnchor::kind("ident");
    left_node.auto_bind = CaptureBinding::Named(left.clone());
    let mut right_node = AutoAnchor::kind("ident");
    right_node.auto_bind = CaptureBinding::Named(right.clone());

    let mut root_node = AutoAnchor::kind("binary_expr");
    root_node.auto_bind = CaptureBinding::Named(root.clone());
    root_node.auto_tests = vec![NodeTest::Op(vec!["==".into(), "!=".into()])];
    root_node.auto_edges = vec![
        ContextEdge::direct(ContextAxis::Field("left".into()), left_node),
        ContextEdge::direct(ContextAxis::Field("right".into()), right_node),
    ];

    let spec = QuerySpec::of(RuleArm::Emit {
        clause: QueryClause {
            files: FileFilter {
                path_globs: vec!["src/**".into()],
                ..FileFilter::any()
            },
            conditions: vec![FactCondition::eq(
                FactExpr::fact(&left, SyntaxProperty::ExpressionKey),
                FactExpr::fact(&right, SyntaxProperty::ExpressionKey),
            )],
            ..QueryClause::matching(root_node)
        },
        primary: root,
        extent: EmitExtent::Primary,
        suppression: SuppressionPolicy::None,
    });
    let built = builder
        .build_match(&spec, &vocab, node_count, caps)
        .expect("valid query spec builds cleanly");

    assert!(built.alternatives.is_empty());
    assert_eq!(built.first.extent, MatchExtent::Single);
    assert_eq!(built.first.root.element, MatchElement::Node);
    assert_eq!(built.first.root.kinds, vec![KindBits::from(1_u16)]);
    assert_eq!(built.first.root.capture, CaptureMode::Project);
    assert_eq!(
        built.first.root.tests,
        vec![StructuralTest::OpSpelling(vec![
            WordText::from("=="),
            WordText::from("!="),
        ])]
    );
    assert_eq!(built.first.root.edges.len(), 2_usize);
    assert_eq!(
        built.first.root.edges[0].navigation,
        Navigation::Field(FieldCode::from(0_u16))
    );
    assert_eq!(built.first.root.edges[0].through, EdgePath::Direct);
    assert_eq!(built.first.root.edges[0].seal, Seal::Exists);
    assert_eq!(built.first.root.edges[0].key, EdgeKey::Unkeyed);
    assert_eq!(
        built.first.root.edges[0].target.kinds,
        vec![KindBits::from(2_u16)]
    );
    assert_eq!(
        built.first.root.edges[0].target.capture,
        CaptureMode::Operand(Count(1_usize))
    );
    assert_eq!(
        built.first.root.edges[1].navigation,
        Navigation::Field(FieldCode::from(1_u16))
    );
    assert_eq!(
        built.first.root.edges[1].target.capture,
        CaptureMode::Operand(Count(2_usize))
    );
    assert_eq!(
        built.first.conditions,
        vec![
            MatchCondition {
                left: MatchValue::Read(Count::ZERO, MatchProperty::File),
                comparison: Comparison::Glob,
                right: MatchValue::Bytes(WordText::from("src/**")),
            },
            MatchCondition {
                left: MatchValue::Read(
                    Count(1_usize),
                    MatchProperty::Fact(SyntaxProperty::ExpressionKey)
                ),
                comparison: Comparison::Equal,
                right: MatchValue::Read(
                    Count(2_usize),
                    MatchProperty::Fact(SyntaxProperty::ExpressionKey)
                ),
            },
        ]
    );
}

#[test]
fn sorts_inline_tests_cheapest_first() {
    let (vocab, node_count) = sample_vocab();
    let caps = full_capabilities();
    let builder = make_builder();
    let mut tok = AutoAnchor::kind("comment");
    tok.auto_bind = CaptureBinding::Named("tok".into());
    tok.auto_tests = vec![
        NodeTest::Matches("TODO".into()),
        NodeTest::Text("TODO".into()),
        NodeTest::LineHead,
    ];
    let spec = QuerySpec::of(emit_arm(QueryClause::matching(tok), "tok"));
    let plan = builder
        .build_match(&spec, &vocab, node_count, caps)
        .expect("token query compiles");
    assert_eq!(
        plan.first.root.tests,
        vec![
            StructuralTest::LineHead,
            StructuralTest::Source(WordText::from("TODO")),
            StructuralTest::Matches(WordText::from("TODO")),
        ]
    );
}

#[test]
fn exercises_all_constructors_and_produces_valid_plans() {
    let (vocab, node_count) = sample_vocab();
    let caps = full_capabilities();
    let builder = make_builder();

    let files = FileFilter {
        path_globs: vec!["src/**".into()],
        exclude_path_globs: vec!["target/**".into()],
        path_matches: vec!["src/.*".into()],
        path_excludes: vec!["vendor/.*".into()],
        path_prefixes: vec!["src/".into()],
        path_suffixes: vec![".txt".into()],
        executable: FileFlagFilter::Forbidden,
        readable: FileFlagFilter::Required,
        module_globs: vec!["app::*".into()],
    };

    let mut wrapper_edge = ContextEdge::direct(ContextAxis::Child, named_node("ident", "c"));
    wrapper_edge.path = ContextPath::ThroughAny(vec![WrapperBranch {
        wrapper_tests: vec![NodeTest::LineHead],
        ..WrapperBranch::field("binary_expr", "left")
    }]);

    let mut keyed_edge = ContextEdge::direct(ContextAxis::After, named_node("ident", "sib"));
    keyed_edge.key = QueryEdgeKeySpec::By {
        sibling: "sib".into(),
        owner: "n".into(),
        property: FactProperty::Text,
    };

    let mut outside_edge = ContextEdge::direct(ContextAxis::Parent, AutoAnchor::kind("module"));
    outside_edge.path = ContextPath::Outside(vec!["module".into()]);
    outside_edge.seal = BranchCount::Absent;

    let mut node_anchor = AutoAnchor::kinds(["binary_expr", "ident"]);
    node_anchor.auto_bind = CaptureBinding::Named("n".into());
    node_anchor.auto_tests = vec![
        NodeTest::TextIn(vec!["foo".into(), "bar".into()]),
        NodeTest::ExcludeOp(vec!["!=".into()]),
        NodeTest::Line(1_usize.into()),
        NodeTest::LineHead,
        NodeTest::Fact(FactInlineTest::text(
            SyntaxProperty::StaticName,
            OrderComparison::Equal,
            "foo",
        )),
    ];
    node_anchor.auto_edges = vec![
        wrapper_edge,
        keyed_edge,
        outside_edge,
        ContextEdge::direct(ContextAxis::Child, AutoAnchor::except(["module"])),
        ContextEdge::direct(ContextAxis::Contains, AutoAnchor::kind("ident")),
        ContextEdge::direct(ContextAxis::Parent, AutoAnchor::kind("module")),
        ContextEdge::direct(ContextAxis::Ancestor, AutoAnchor::kind("module")),
    ];

    let clause = QueryClause {
        files,
        conditions: vec![
            FactCondition::ne(
                FactExpr::Lower(Box::new(FactExpr::read("n", FactProperty::Text))),
                FactExpr::literal("zzz"),
            ),
            FactCondition::lt(
                FactExpr::CharLen(Box::new(FactExpr::text_of("n"))),
                FactExpr::int(100_i64),
            ),
            FactCondition::gt(
                FactExpr::maximum(FactSeries::Start("c".into())),
                FactExpr::int(-1_i64),
            ),
            FactCondition::comparing(
                FactExpr::distinct_count(FactSeries::Start("c".into())),
                FactComparison::AtLeast,
                FactExpr::int(0_i64),
            ),
        ],
        or_groups: vec![FactDisjunction {
            branches: vec![vec![FactCondition::comparing(
                FactExpr::text_of("n"),
                FactComparison::In,
                FactExpr::text_set(["foo", "bar"]),
            )]],
        }],
        ..QueryClause::matching(node_anchor)
    };

    let mut ex_node = AutoAnchor::kind("ident");
    ex_node.auto_bind = CaptureBinding::Named("ex".into());
    ex_node.auto_tests = vec![NodeTest::Text("skip".into())];
    let exclude_arm = RuleArm::Exclude {
        clause: QueryClause::matching(ex_node),
        target: "ex".into(),
    };

    let spec = QuerySpec {
        arms: vec![
            RuleArm::Emit {
                clause,
                primary: "n".into(),
                extent: EmitExtent::Primary,
                suppression: SuppressionPolicy::scoped("allow_x", SuppressionScope::Finding),
            },
            exclude_arm,
        ],
    };

    let plan = builder
        .build_match(&spec, &vocab, node_count, caps)
        .expect("full constructor spec compiles");
    assert_eq!(plan.alternatives.len(), 1_usize);
    assert_eq!(plan.first.or_groups.len(), 1_usize);

    let line_spec = QuerySpec::of(RuleArm::Emit {
        clause: QueryClause::matching(LineAnchor {
            scope: LineScope::Outside(vec!["binary_expr".into()]),
            bind: CaptureBinding::Named("l".into()),
            tests: vec![LexicalTest::Matches("TODO".into()), LexicalTest::LineHead],
            edges: vec![LineEdge {
                axis: LineEdgeAxis::Next,
                seal: BranchCount::Exists,
                target: Box::new(LineAnchor::any()),
            }],
        }),
        primary: "l".into(),
        extent: EmitExtent::Line,
        suppression: SuppressionPolicy::audit_comments(
            ["R1"],
            "(?P<disable>disable)",
            "(?P<name>[A-Z0-9]+)",
        ),
    });
    let line_plan = builder
        .build_match(&line_spec, &vocab, node_count, caps)
        .expect("line anchor with neighbor and audit comments compiles");
    assert_eq!(line_plan.first.root.edges.len(), 1_usize);

    let mut tok = AutoAnchor::kinds(["comment"]);
    tok.auto_bind = CaptureBinding::Named("t".into());
    tok.auto_tests = vec![NodeTest::Excludes("IGNORE".into())];
    tok.auto_edges = vec![ContextEdge::direct(
        ContextAxis::Parent,
        AutoAnchor::kinds(["module"]),
    )];
    let tok_spec = QuerySpec::of(emit_arm(QueryClause::matching(tok), "t"));
    let tok_plan = builder
        .build_match(&tok_spec, &vocab, node_count, caps)
        .expect("token anchor with excludes and parent element compiles");
    assert_eq!(tok_plan.first.root.edges.len(), 1_usize);

    let pred = ComparePredSpec::conjunction(
        ComparePredSpec::conjunction(
            ComparePredSpec::conjunction(
                ComparePredSpec::conjunction(
                    ComparePredSpec::eq(
                        CompareValueExpr::col("d1", "name"),
                        CompareValueExpr::col("d2", "name"),
                    ),
                    ComparePredSpec::exists(
                        CompareBindingSpec::bind("d3", "defs"),
                        ComparePredSpec::eq(
                            CompareValueExpr::col("d3", "name"),
                            CompareValueExpr::col("d1", "name"),
                        ),
                    ),
                ),
                ComparePredSpec::not_exists(
                    CompareBindingSpec::bind("d4", "defs"),
                    ComparePredSpec::eq(
                        CompareValueExpr::col("d4", "name"),
                        CompareValueExpr::col("d1", "name"),
                    ),
                ),
            ),
            ComparePredSpec::disjunction(
                ComparePredSpec::eq(
                    CompareValueExpr::col("d1", "name"),
                    CompareValueExpr::text("sentinel"),
                ),
                ComparePredSpec::eq(
                    CompareValueExpr::col("d1", "name"),
                    CompareValueExpr::text("other"),
                ),
            ),
        ),
        ComparePredSpec::count(
            CompareBindingSpec::bind("d5", "defs"),
            CompareDistinctSpec::AllRows,
            ComparePredSpec::eq(
                CompareValueExpr::col("d5", "name"),
                CompareValueExpr::col("d1", "name"),
            ),
            OrderComparison::AtLeast,
            CompareValueExpr::int(1_i64),
        ),
    );

    let mut compare_clause = CompareClauseSpec::clause(
        vec![
            CompareBindingSpec::bind("d1", "defs"),
            CompareBindingSpec::bind("d2", "defs"),
        ],
        pred,
        "d1",
        "loc",
    );
    compare_clause.compare_fields.push(CompareEmitFieldSpec {
        name: "dup_name".into(),
        expr: CompareValueExpr::col("d1", "name"),
    });

    let mut extract_root = AutoAnchor::kind("binary_expr");
    extract_root.auto_edges = vec![
        ContextEdge::direct(
            ContextAxis::Field("left".into()),
            named_node("ident", "lhs"),
        ),
        ContextEdge::direct(
            ContextAxis::Field("right".into()),
            named_node("ident", "rhs"),
        ),
    ];
    let multi = MultiQuerySpec {
        extracts: vec![ExtractClauseSpec {
            clause: QueryClause::matching(extract_root),
            primary: CaptureBinding::Anonymous,
            extent: EmitExtent::Primary,
            relation: "defs".into(),
            columns: vec![
                ExtractColumnSpec::scalar("name", FactExpr::text_of("lhs")),
                ExtractColumnSpec::hull_span("loc", "lhs", "rhs"),
            ],
            suppression: SuppressionPolicy::None,
        }],
        compares: vec![compare_clause],
        ..MultiQuerySpec::empty()
    };
    let multi_plan = builder
        .build_query(&multi, &vocab, node_count, &[], caps)
        .expect("multi-stage query with hull_span and subqueries builds");
    assert_eq!(multi_plan.extract_plan.clauses.len(), 1_usize);
    assert_eq!(multi_plan.compare_plan.clauses.len(), 1_usize);

    let mut file_anchor = FileAnchor::whole();
    file_anchor.bind = CaptureBinding::Named("f".into());
    file_anchor.edges = vec![ContextEdge::direct(ContextAxis::Child, AutoAnchor::any())];
    let file_edge_plan = builder
        .build_match(
            &QuerySpec::of(emit_arm(QueryClause::matching(file_anchor), "f")),
            &vocab,
            node_count,
            caps,
        )
        .expect("file anchor with child element edge builds");
    assert_eq!(file_edge_plan.first.root.edges.len(), 1_usize);
}

#[test]
fn reaches_all_query_build_error_variants() {
    let (vocab, node_count) = sample_vocab();
    let caps = full_capabilities();
    let builder = make_builder();

    let empty_spec = QuerySpec { arms: Vec::new() };
    assert!(matches!(
        builder.build_match(&empty_spec, &vocab, node_count, caps),
        Err(QueryBuildError::MissingEmitArm)
    ));

    let unknown_kind = QuerySpec::of(emit_arm(
        QueryClause::matching(named_node("bogus", "n")),
        "n",
    ));
    assert!(matches!(
        builder.build_match(&unknown_kind, &vocab, node_count, caps),
        Err(QueryBuildError::UnknownKind(_))
    ));

    let mut unknown_field_node = named_node("binary_expr", "b");
    unknown_field_node.auto_edges = vec![ContextEdge::direct(
        ContextAxis::Field("missing_field".into()),
        AutoAnchor::kind("ident"),
    )];
    let unknown_field = QuerySpec::of(emit_arm(QueryClause::matching(unknown_field_node), "b"));
    assert!(matches!(
        builder.build_match(&unknown_field, &vocab, node_count, caps),
        Err(QueryBuildError::UnknownField(_))
    ));

    let mut wildcard_node = AutoAnchor::any();
    wildcard_node.auto_bind = CaptureBinding::Named("n".into());
    let wildcard = QuerySpec::of(emit_arm(QueryClause::matching(wildcard_node), "n"));
    assert!(matches!(
        builder.build_match(&wildcard, &vocab, node_count, caps),
        Err(QueryBuildError::WildcardRootForbidden)
    ));

    let mut bad_op_node = named_node("binary_expr", "b");
    bad_op_node.auto_tests = vec![NodeTest::Op(vec!["???".into()])];
    let bad_op = QuerySpec::of(emit_arm(QueryClause::matching(bad_op_node), "b"));
    assert!(matches!(
        builder.build_match(&bad_op, &vocab, node_count, caps),
        Err(QueryBuildError::InvalidOperator)
    ));

    let mut dup_cap_node = named_node("binary_expr", "dup");
    dup_cap_node.auto_edges = vec![ContextEdge::direct(
        ContextAxis::Field("left".into()),
        named_node("ident", "dup"),
    )];
    let dup_cap = QuerySpec::of(emit_arm(QueryClause::matching(dup_cap_node), "dup"));
    assert!(matches!(
        builder.build_match(&dup_cap, &vocab, node_count, caps),
        Err(QueryBuildError::DuplicateCapture(_))
    ));

    let unbound = QuerySpec::of(emit_arm(
        QueryClause::matching(named_node("ident", "x")),
        "missing_cap",
    ));
    assert!(matches!(
        builder.build_match(&unbound, &vocab, node_count, caps),
        Err(QueryBuildError::UnboundCapture(_))
    ));

    let mut conflicting_tok = AutoAnchor::kind("comment");
    conflicting_tok.auto_bind = CaptureBinding::Named("c".into());
    conflicting_tok.auto_tests = vec![
        NodeTest::Capture("(a)".into()),
        NodeTest::Capture("(b)".into()),
    ];
    let conflicting_cap = QuerySpec::of(emit_arm(QueryClause::matching(conflicting_tok), "c"));
    assert!(matches!(
        builder.build_match(&conflicting_cap, &vocab, node_count, caps),
        Err(QueryBuildError::ConflictingCapturePattern)
    ));

    let mut bad_struct_tok = AutoAnchor::kind("comment");
    bad_struct_tok.auto_bind = CaptureBinding::Named("c".into());
    bad_struct_tok.auto_edges = vec![ContextEdge::direct(
        ContextAxis::Child,
        AutoAnchor::kind("ident"),
    )];
    let bad_struct = QuerySpec::of(emit_arm(QueryClause::matching(bad_struct_tok), "c"));
    assert!(matches!(
        builder.build_match(&bad_struct, &vocab, node_count, caps),
        Err(QueryBuildError::InvalidStructure)
    ));

    let bad_expr = QuerySpec::of(emit_arm(
        QueryClause {
            conditions: vec![FactCondition::eq(
                FactExpr::text_of("n"),
                FactExpr::int(42_i64),
            )],
            ..QueryClause::matching(named_node("ident", "n"))
        },
        "n",
    ));
    assert!(matches!(
        builder.build_match(&bad_expr, &vocab, node_count, caps),
        Err(QueryBuildError::InvalidExpression)
    ));

    let mut zero_line_node = named_node("ident", "n");
    zero_line_node.auto_tests = vec![NodeTest::Line(0_usize.into())];
    let zero_line = QuerySpec::of(emit_arm(QueryClause::matching(zero_line_node), "n"));
    assert!(matches!(
        builder.build_match(&zero_line, &vocab, node_count, caps),
        Err(QueryBuildError::OutOfRange)
    ));

    let bad_dir = QuerySpec::of(RuleArm::Emit {
        clause: QueryClause::matching(named_node("ident", "n")),
        primary: "n".into(),
        extent: EmitExtent::Primary,
        suppression: SuppressionPolicy::comments(
            ["R1"],
            "^no-action-group$",
            "(?P<name>[A-Z0-9]+)",
        ),
    });
    assert!(matches!(
        builder.build_match(&bad_dir, &vocab, node_count, caps),
        Err(QueryBuildError::InvalidDirectiveGrammar)
    ));

    let mut restricted = full_capabilities();
    restricted.supported_properties = SyntaxPropertyMask::EMPTY;
    let needs_fact = QuerySpec::of(emit_arm(
        QueryClause {
            conditions: vec![FactCondition::eq(
                FactExpr::fact("n", SyntaxProperty::StaticName),
                FactExpr::literal("foo"),
            )],
            ..QueryClause::matching(named_node("ident", "n"))
        },
        "n",
    ));
    assert!(matches!(
        builder.build_match(&needs_fact, &vocab, node_count, restricted),
        Err(QueryBuildError::UnsupportedProperty(
            SyntaxProperty::StaticName
        ))
    ));

    let mut bare_line_anchor = LineAnchor::any();
    bare_line_anchor.bind = CaptureBinding::Named("l".into());
    let bare_line = QuerySpec::of(emit_arm(QueryClause::matching(bare_line_anchor), "l"));
    assert!(matches!(
        builder.build_match(&bare_line, &vocab, node_count, caps),
        Err(QueryBuildError::UnindexableRoot)
    ));

    let hosted = vec![RelationSchema {
        name: WordText::from("files"),
        columns: vec![RelationColumnSchema {
            name: WordText::from("path"),
            cell_type: CompareCellType::File,
        }],
    }];
    let cartesian = MultiQuerySpec {
        compares: vec![CompareClauseSpec::clause(
            vec![
                CompareBindingSpec::bind("a", "files"),
                CompareBindingSpec::bind("b", "files"),
            ],
            ComparePredSpec::True,
            "a",
            "path",
        )],
        ..MultiQuerySpec::empty()
    };
    assert!(matches!(
        builder.build_query(&cartesian, &vocab, node_count, &hosted, caps),
        Err(QueryBuildError::UnboundedScanOrJoin)
    ));

    let mut bad_regex_tok = AutoAnchor::kind("comment");
    bad_regex_tok.auto_bind = CaptureBinding::Named("c".into());
    bad_regex_tok.auto_tests = vec![NodeTest::Matches("[unclosed".into())];
    let bad_regex = QuerySpec::of(emit_arm(QueryClause::matching(bad_regex_tok), "c"));
    assert!(matches!(
        builder.build_match(&bad_regex, &vocab, node_count, caps),
        Err(QueryBuildError::InvalidPattern)
    ));

    let reserved_rel = MultiQuerySpec {
        extracts: vec![ExtractClauseSpec {
            clause: QueryClause::matching(named_node("ident", "n")),
            primary: CaptureBinding::Anonymous,
            extent: EmitExtent::Primary,
            relation: "files".into(),
            columns: vec![ExtractColumnSpec::span("loc", "n")],
            suppression: SuppressionPolicy::None,
        }],
        ..MultiQuerySpec::empty()
    };
    assert!(matches!(
        builder.build_query(&reserved_rel, &vocab, node_count, &hosted, caps),
        Err(QueryBuildError::InvalidRelation(_))
    ));

    let dup_col = MultiQuerySpec {
        extracts: vec![ExtractClauseSpec {
            clause: QueryClause::matching(named_node("ident", "n")),
            primary: CaptureBinding::Anonymous,
            extent: EmitExtent::Primary,
            relation: "defs".into(),
            columns: vec![
                ExtractColumnSpec::span("loc", "n"),
                ExtractColumnSpec::span("loc", "n"),
            ],
            suppression: SuppressionPolicy::None,
        }],
        ..MultiQuerySpec::empty()
    };
    assert!(matches!(
        builder.build_query(&dup_col, &vocab, node_count, &hosted, caps),
        Err(QueryBuildError::InvalidColumn(_))
    ));

    let mut bare_tok_anchor = AutoAnchor::any();
    bare_tok_anchor.auto_bind = CaptureBinding::Named("t".into());
    let bare_tok = QuerySpec::of(emit_arm(QueryClause::matching(bare_tok_anchor), "t"));
    assert!(matches!(
        builder.build_match(&bare_tok, &vocab, node_count, caps),
        Err(QueryBuildError::WildcardRootForbidden)
    ));

    let exclude_first = QuerySpec::of(RuleArm::ExcludeKeyed {
        clause: QueryClause::matching(named_node("ident", "x")),
        target: "x".into(),
        key: "x".into(),
    });
    assert!(matches!(
        builder.build_match(&exclude_first, &vocab, node_count, caps),
        Err(QueryBuildError::MissingEmitArm)
    ));
}

/// Fault-injecting `PatternLowerServicePort` proving `QueryBuildError::Pattern` mapping.
struct PatternFaultStub;

impl PatternLowerServicePort for PatternFaultStub {
    fn check_descendant_scans(
        &self,
        _root: &StructuralMatch,
        _vocabulary: &KindVocabulary,
        _multi_valued_fields: MultiValuedFields,
    ) -> Result<(), PatternFault> {
        Err(PatternFault::Element)
    }

    fn finalize_clause(
        &self,
        _clause: MatchClause,
        _names: SlotNames,
        _vocabulary: &KindVocabulary,
        _node_count: Count,
        _multi_valued_fields: MultiValuedFields,
    ) -> Result<MatchClause, PatternFault> {
        Err(PatternFault::Element)
    }

    fn finalize_clause_with_pinned(
        &self,
        _clause: MatchClause,
        _names: SlotNames,
        _vocabulary: &KindVocabulary,
        _node_count: Count,
        _multi_valued_fields: MultiValuedFields,
        _pinned_slots: &[Count],
    ) -> Result<MatchClause, PatternFault> {
        Err(PatternFault::Element)
    }
}

/// Fault-injecting `CompareLowererServicePort` proving `ComparePlanError` mapping.
struct CompareFaultStub;

impl CompareLowererServicePort for CompareFaultStub {
    fn classify_scalar_equi_pair(
        &self,
        _left: &CompareExpr,
        _right: &CompareExpr,
        _joined: &[Count],
        _next_binding: Count,
    ) -> ScalarEquiDir {
        ScalarEquiDir::None
    }

    fn glob_to_regex_source(&self, glob: &WordText) -> WordText {
        glob.clone()
    }

    fn admit_match_clause(
        &self,
        _clause: &MatchClause,
        _capabilities: ProviderCapabilities,
    ) -> Result<(), ComparePlanError> {
        Err(ComparePlanError::UnindexableClause)
    }

    fn admit_match_clause_cached(
        &self,
        _clause: &MatchClause,
        _capabilities: ProviderCapabilities,
        _cache: &mut PatternValidationCache,
    ) -> Result<(), ComparePlanError> {
        Err(ComparePlanError::UnindexableClause)
    }

    fn admit_compare_clause(&self, _clause: &CompareClause) -> Result<(), ComparePlanError> {
        Err(ComparePlanError::UnboundedJoin)
    }

    fn admit_compare_clause_cached(
        &self,
        _clause: &CompareClause,
        _cache: &mut PatternValidationCache,
    ) -> Result<(), ComparePlanError> {
        Err(ComparePlanError::UnboundedJoin)
    }
}

#[test]
fn maps_underlying_pattern_and_compare_port_faults() {
    let (vocab, node_count) = sample_vocab();
    let caps = full_capabilities();
    let spec = QuerySpec::of(emit_arm(
        QueryClause::matching(named_node("ident", "x")),
        "x",
    ));

    let real_cmp = compare_lowerer::factory::new(Off);
    let pat_fault_builder =
        factory::new(builder::factory::new(PatternFaultStub, real_cmp, Off), Off);
    assert!(matches!(
        pat_fault_builder.build_match(&spec, &vocab, node_count, caps),
        Err(QueryBuildError::Pattern(PatternFault::Element))
    ));

    let real_pat = pattern_lower::factory::new(pattern_lowerer::factory::new(Off), Off);
    let cmp_fault_builder =
        factory::new(builder::factory::new(real_pat, CompareFaultStub, Off), Off);
    assert!(matches!(
        cmp_fault_builder.build_match(&spec, &vocab, node_count, caps),
        Err(QueryBuildError::UnindexableRoot)
    ));
}

#[test]
fn builds_element_file_wrapper_inline_fact_and_bounds_specs() {
    let (vocab, node_count) = sample_vocab();
    let caps = full_capabilities();
    let builder = make_builder();

    let mut left_edge = ContextEdge::direct(
        ContextAxis::Field("left".into()),
        named_node("ident", "lhs"),
    );
    left_edge.path = ContextPath::ThroughAny(vec![
        WrapperBranch::field("binary_expr", "left"),
        WrapperBranch::any_child("module"),
    ]);

    let mut right_edge = ContextEdge::direct(
        ContextAxis::Field("right".into()),
        AutoAnchor::kind("ident"),
    );
    right_edge.seal = BranchCount::MoreThan(RepeatCount::ZERO);

    let mut elem = AutoAnchor::kind("binary_expr");
    elem.auto_bind = CaptureBinding::Named("e".into());
    elem.auto_tests = vec![
        NodeTest::Fact(FactInlineTest::text(
            SyntaxProperty::StaticName,
            OrderComparison::Equal,
            "foo",
        )),
        NodeTest::Fact(FactInlineTest::text_set(
            SyntaxProperty::StaticName,
            SetMembership::In,
            ["foo", "bar"],
        )),
        NodeTest::Fact(FactInlineTest::number(
            SyntaxProperty::NumericValue,
            OrderComparison::AtMost,
            4_i64,
        )),
        NodeTest::Fact(FactInlineTest::pattern(
            SyntaxProperty::StaticName,
            RegexPolarity::Matches,
            "^foo",
        )),
    ];
    elem.auto_edges = vec![left_edge, right_edge];

    let elem_spec = QuerySpec::of(RuleArm::Emit {
        clause: QueryClause::matching(elem),
        primary: "e".into(),
        extent: EmitExtent::Bounds(EmitBound::start("e"), EmitBound::end("lhs")),
        suppression: SuppressionPolicy::None,
    });
    let elem_plan = builder
        .build_match(&elem_spec, &vocab, node_count, caps)
        .expect("element anchor with wrapper branches, inline fact, and composable bounds builds");
    assert_eq!(elem_plan.first.root.edges.len(), 2_usize);
    assert!(matches!(elem_plan.first.extent, MatchExtent::Bounds(_, _)));

    let mut file_anchor = FileAnchor::whole();
    file_anchor.bind = CaptureBinding::Named("f".into());
    file_anchor.tests = vec![FileTest::Matches("TODO".into())];
    let file_spec = QuerySpec::of(emit_arm(QueryClause::matching(file_anchor), "f"));
    let file_plan = builder
        .build_match(&file_spec, &vocab, node_count, caps)
        .expect("file anchor with regex test builds");
    assert_eq!(file_plan.first.root.capture, CaptureMode::Project);
    assert_eq!(file_plan.first.root.tests.len(), 1_usize);
}

#[test]
fn pack_build_deduplicates_shared_directives_and_still_rejects_invalid_patterns() {
    let (vocab, node_count) = sample_vocab();
    let caps = full_capabilities();
    let builder = make_builder();

    let valid_directive = RegexPattern::from(
        r"(?i)(?:^|\s)noqa(?:(?P<same>:\s*(?P<list>[A-Z0-9,\s]+))|(?P<file_any>\s*$))",
    );
    let valid_entry = RegexPattern::from(r"[A-Z]+[0-9]+");

    let make_arm = |rule_code: &str, directive: RegexPattern, entry: RegexPattern| RuleArm::Emit {
        clause: QueryClause::matching(named_node("ident", "x")),
        primary: "x".into(),
        extent: EmitExtent::Primary,
        suppression: SuppressionPolicy::Comments {
            rules: vec![LiteralText::from(rule_code)],
            directive,
            entry,
        },
    };

    // 100-arm single rule sharing the exact same directive + entry regexes.
    let mut hundred_arms = Vec::with_capacity(100_usize);
    for idx in 0_usize..100_usize {
        hundred_arms.push(make_arm(
            &format!("R{idx:03}"),
            valid_directive.clone(),
            valid_entry.clone(),
        ));
    }
    let big_spec = QuerySpec { arms: hundred_arms };
    let single_plan = builder
        .build_match(&big_spec, &vocab, node_count, caps)
        .expect("100-arm rule with shared directive builds cleanly");
    assert_eq!(single_plan.alternatives.len(), 99_usize);

    // Pack of 50 rules builds identically via build_match_pack and build_query_pack.
    let match_pack_specs: Vec<QuerySpec> = (0_usize..50_usize)
        .map(|idx| {
            QuerySpec::of(make_arm(
                &format!("P{idx:03}"),
                valid_directive.clone(),
                valid_entry.clone(),
            ))
        })
        .collect();
    let match_pack_plans = builder
        .build_match_pack(&match_pack_specs, &vocab, node_count, caps)
        .expect("50-rule match pack builds cleanly")
        .0;
    assert_eq!(match_pack_plans.len(), 50_usize);
    let ref_plan = builder
        .build_match(&match_pack_specs[0], &vocab, node_count, caps)
        .expect("reference single build");
    assert_eq!(match_pack_plans[0], ref_plan);

    let query_pack_specs: Vec<MultiQuerySpec> = match_pack_specs
        .iter()
        .cloned()
        .map(|spec| MultiQuerySpec {
            match_query: MatchQueryStage::Present(spec),
            ..MultiQuerySpec::empty()
        })
        .collect();
    let query_pack_plans = builder
        .build_query_pack(&query_pack_specs, &vocab, node_count, &[], caps)
        .expect("50-rule query pack builds cleanly")
        .0;
    assert_eq!(query_pack_plans.len(), 50_usize);
    assert!(
        builder
            .build_match_pack(&[], &vocab, node_count, caps)
            .expect("empty match pack")
            .0
            .is_empty()
    );
    assert!(
        builder
            .build_query_pack(&[], &vocab, node_count, &[], caps)
            .expect("empty query pack")
            .0
            .is_empty()
    );

    // Invalid action-less directive on arm #2 MUST still fail.
    let bad_arm2 = QuerySpec {
        arms: vec![
            make_arm("R001", valid_directive.clone(), valid_entry.clone()),
            make_arm(
                "R002",
                RegexPattern::from(r"(?P<same>noqa)|actionless_branch"),
                valid_entry.clone(),
            ),
        ],
    };
    assert_eq!(
        builder.build_match(&bad_arm2, &vocab, node_count, caps),
        Err(QueryBuildError::InvalidDirectiveGrammar)
    );

    // Invalid entry regex on rule #2 in a pack MUST still fail with exact rule_index = 2.
    let mut bad_pack = vec![
        QuerySpec::of(make_arm(
            "R000",
            valid_directive.clone(),
            valid_entry.clone(),
        )),
        QuerySpec::of(make_arm(
            "R001",
            valid_directive.clone(),
            valid_entry.clone(),
        )),
        QuerySpec::of(make_arm(
            "R002",
            valid_directive.clone(),
            RegexPattern::from("[unclosed"),
        )),
    ];
    assert_eq!(
        builder.build_match_pack(&bad_pack, &vocab, node_count, caps),
        Err(QueryPackBuildError {
            rule_index: Count(2_usize),
            error: QueryBuildError::InvalidPattern,
        })
    );

    // Same exact attribution in build_query_pack.
    let bad_multi_pack: Vec<MultiQuerySpec> = bad_pack
        .drain(..)
        .map(|spec| MultiQuerySpec {
            match_query: MatchQueryStage::Present(spec),
            ..MultiQuerySpec::empty()
        })
        .collect();
    assert_eq!(
        builder.build_query_pack(&bad_multi_pack, &vocab, node_count, &[], caps),
        Err(QueryPackBuildError {
            rule_index: Count(2_usize),
            error: QueryBuildError::InvalidPattern,
        })
    );
}

#[test]
fn auto_anchor_infers_node_token_and_element_from_vocabulary() {
    let (vocab, node_count) = sample_vocab();
    let caps = full_capabilities();
    let builder = make_builder();

    // 1. All-node kinds -> MatchElement::Node.
    let mut node_auto = AutoAnchor::kinds(["binary_expr", "ident"]);
    node_auto.auto_tests = vec![NodeTest::Op(vec!["==".into()])];
    node_auto.auto_bind = CaptureBinding::Named("n".into());
    let node_plan = builder
        .build_match(
            &QuerySpec::of(RuleArm::Emit {
                clause: QueryClause::matching(node_auto),
                primary: "n".into(),
                extent: EmitExtent::Primary,
                suppression: SuppressionPolicy::None,
            }),
            &vocab,
            node_count,
            caps,
        )
        .expect("all-node AutoAnchor resolves to MatchElement::Node");
    assert_eq!(node_plan.first.root.element, MatchElement::Node);
    assert_eq!(
        node_plan.first.root.kinds,
        vec![KindBits::from(1_u16), KindBits::from(2_u16)]
    );

    // 2. All-token kinds -> MatchElement::Token (allows lexical regex).
    let mut tok_auto = AutoAnchor::kind("comment");
    tok_auto.auto_tests = vec![NodeTest::Matches("TODO".into())];
    tok_auto.auto_bind = CaptureBinding::Named("t".into());
    let tok_plan = builder
        .build_match(
            &QuerySpec::of(RuleArm::Emit {
                clause: QueryClause::matching(tok_auto),
                primary: "t".into(),
                extent: EmitExtent::Primary,
                suppression: SuppressionPolicy::None,
            }),
            &vocab,
            node_count,
            caps,
        )
        .expect("all-token AutoAnchor resolves to MatchElement::Token");
    assert_eq!(tok_plan.first.root.element, MatchElement::Token);
    assert_eq!(tok_plan.first.root.kinds, vec![KindBits::from(3_u16)]);

    // 3. Mixed node + token kinds -> MatchElement::Element.
    let mut mixed_auto = AutoAnchor::kinds(["ident", "comment"]);
    mixed_auto.auto_bind = CaptureBinding::Named("m".into());
    let mixed_plan = builder
        .build_match(
            &QuerySpec::of(RuleArm::Emit {
                clause: QueryClause::matching(mixed_auto),
                primary: "m".into(),
                extent: EmitExtent::Primary,
                suppression: SuppressionPolicy::None,
            }),
            &vocab,
            node_count,
            caps,
        )
        .expect("mixed AutoAnchor resolves to MatchElement::Element");
    assert_eq!(mixed_plan.first.root.element, MatchElement::Element);
    assert_eq!(
        mixed_plan.first.root.kinds,
        vec![KindBits::from(2_u16), KindBits::from(3_u16)]
    );

    // 4. Nested AutoAnchor::except on node kinds and nested AutoAnchor::any both resolve to Node.
    let mut nested_except_root = AutoAnchor::kind("module");
    nested_except_root.auto_bind = CaptureBinding::Named("e".into());
    nested_except_root.auto_edges = vec![
        ContextEdge::direct(
            ContextAxis::Child,
            AutoAnchor::except(["module", "binary_expr"]),
        ),
        ContextEdge::direct(ContextAxis::Child, AutoAnchor::any()),
    ];
    let except_plan = builder
        .build_match(
            &QuerySpec::of(RuleArm::Emit {
                clause: QueryClause::matching(nested_except_root),
                primary: "e".into(),
                extent: EmitExtent::Primary,
                suppression: SuppressionPolicy::None,
            }),
            &vocab,
            node_count,
            caps,
        )
        .expect("nested except node AutoAnchor resolves to MatchElement::Node");
    assert_eq!(except_plan.first.root.element, MatchElement::Node);
    assert_eq!(
        except_plan.first.root.edges[0].target.element,
        MatchElement::Node
    );
    assert_eq!(
        except_plan.first.root.edges[1].target.element,
        MatchElement::Node
    );
}

#[test]
fn auto_anchor_rejects_wildcard_root_and_mismatched_tests() {
    let (vocab, node_count) = sample_vocab();
    let caps = full_capabilities();
    let builder = make_builder();

    // 1. Wildcard AutoAnchor::any on root is forbidden.
    let mut root_any = AutoAnchor::any();
    root_any.auto_bind = CaptureBinding::Named("r".into());
    assert_eq!(
        builder.build_match(
            &QuerySpec::of(RuleArm::Emit {
                clause: QueryClause::matching(root_any),
                primary: "r".into(),
                extent: EmitExtent::Primary,
                suppression: SuppressionPolicy::None,
            }),
            &vocab,
            node_count,
            caps,
        ),
        Err(QueryBuildError::WildcardRootForbidden)
    );

    // 2. Lexical regex on Node-resolved AutoAnchor is rejected (lexical-only regex ban).
    let mut bad_node_regex = AutoAnchor::kind("ident");
    bad_node_regex.auto_tests = vec![NodeTest::Matches("^foo$".into())];
    bad_node_regex.auto_bind = CaptureBinding::Named("x".into());
    assert_eq!(
        builder.build_match(
            &QuerySpec::of(RuleArm::Emit {
                clause: QueryClause::matching(bad_node_regex),
                primary: "x".into(),
                extent: EmitExtent::Primary,
                suppression: SuppressionPolicy::None,
            }),
            &vocab,
            node_count,
            caps,
        ),
        Err(QueryBuildError::InvalidStructure)
    );

    // 3. Node-only Op test on Token-resolved AutoAnchor is rejected.
    let mut bad_tok_op = AutoAnchor::kind("comment");
    bad_tok_op.auto_tests = vec![NodeTest::Op(vec!["==".into()])];
    bad_tok_op.auto_bind = CaptureBinding::Named("y".into());
    assert_eq!(
        builder.build_match(
            &QuerySpec::of(RuleArm::Emit {
                clause: QueryClause::matching(bad_tok_op),
                primary: "y".into(),
                extent: EmitExtent::Primary,
                suppression: SuppressionPolicy::None,
            }),
            &vocab,
            node_count,
            caps,
        ),
        Err(QueryBuildError::InvalidStructure)
    );
}

#[test]
fn deep_fact_expr_partial_eq_and_debug_do_not_overflow_small_stack() {
    let handle = Builder::new()
        .stack_size(512 * 1024)
        .spawn(|| {
            let mut left = FactExpr::Text("leaf".into());
            let mut right = FactExpr::Text("leaf".into());
            for _ in 0..500_usize {
                left = FactExpr::Lower(Box::new(left));
                right = FactExpr::Lower(Box::new(right));
            }
            assert_eq!(left, right);
            let diff = FactExpr::Lower(Box::new(right));
            assert_ne!(left, diff);
            let formatted = format!("{left:?}");
            assert!(formatted.starts_with("Lower("));
            assert!(formatted.contains("leaf"));
        })
        .expect("spawn 512 KiB stack thread");
    handle.join().expect("deep FactExpr PartialEq/Debug thread");
}
