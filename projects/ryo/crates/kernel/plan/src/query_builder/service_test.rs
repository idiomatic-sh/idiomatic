//! Unit, contract, compile-rejection, and optimizer-parity tests for `QueryBuilderServicePort`.

use super::concepts::builder;
use super::errors::QueryBuildError;
use super::factory;
use super::interface::QueryBuilderServicePort;
use super::types::{
    CaptureBinding, CompareBindingSpec, CompareClauseSpec, CompareDistinctSpec,
    CompareEmitFieldSpec, ComparePredSpec, CompareValueExpr, ContextAxis, ContextEdge, ContextPath,
    EdgeSeal, ElementAnchor, EmitBound, EmitExtent, ExtractClauseSpec, ExtractColumnSpec,
    FactComparison, FactCondition, FactDisjunction, FactExpr, FactInlineTest, FactProperty,
    FactSeries, FileAnchor, FileFilter, FileFlagFilter, FileTest, LexicalTest, LineAnchor,
    LineEdge, LineEdgeAxis, LineScope, MatchQueryStage, MultiQuerySpec, NodeAnchor, NodeTest,
    OrderComparison, QueryCaptureName, QueryClause, QueryEdgeKeySpec, QueryRepeatCount, QuerySpec,
    RegexPolarity, RuleArm, SetMembership, SuppressionPolicy, SuppressionScope, TokenAnchor,
    WrapperBranchSpec,
};
use crate::compare_plan::concepts::compare_lowerer;
use crate::compare_plan::concepts::compare_lowerer::interface::CompareLowererServicePort;
use crate::compare_plan::errors::ComparePlanError;
use crate::compare_plan::types::{
    CompareCellType, CompareClause, CompareExpr, ParameterBindings, QueryPlan,
    RelationColumnSchema, RelationSchema, ScalarEquiDir, StageOneMatch, ValidatedQuery,
};
use crate::pattern_lower;
use crate::pattern_lower::interface::PatternLowerServicePort;
use crate::pattern_lower::types::{BoundClauses, ConditionEnv, LoweredScalar, RuleDefs};
use crate::pattern_plan::concepts::pattern_lowerer;
use crate::pattern_plan::interface::PatternPlanServicePort as _;
use crate::pattern_plan::types::{
    CaptureMode, MatchClause, MatchExtent, MatchPlan, PatternFault, StructuralMatch, StructuralTest,
};
use instrumentation::Off;
use ryo_relations::description::types::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers, FieldWord,
    FixedName, KindVocabulary, KindWord, LanguageName, MultiValuedFields, ProviderCapabilities,
    RawNameNormalization, StringDecodedSource, SyntaxProperty, SyntaxPropertyMask,
};
use ryo_relations::table::types::Count;
use ryo_ryoql::pattern::types::{
    MatchRule, ParamDefinition, PatternLibrary, QueryProgram, WrittenClause, WrittenValue,
};
use ryo_ryoql::query_tokens::types::WordText;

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
    let cmp_pat = pattern_lower::factory::new(pattern_lowerer::factory::new(Off), Off);
    let cmp = compare_lowerer::factory::new(cmp_pat, Off);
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

fn named_node(kind: &str, bind: &str) -> NodeAnchor {
    let mut node = NodeAnchor::kind(kind);
    node.node_bind = CaptureBinding::Named(bind.into());
    node
}

/// Shared contract checker verifying both `QueryBuilderServicePort` operations.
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
}

#[test]
fn contract_checker_verifies_query_builder_service() {
    let builder = make_builder();
    check(&builder);
}

#[test]
fn builds_canonical_binary_expr_match_with_exact_ryoql_parity() {
    let (vocab, node_count) = sample_vocab();
    let caps = full_capabilities();
    let builder = make_builder();

    let root = QueryCaptureName::from("root");
    let left = QueryCaptureName::from("left");
    let right = QueryCaptureName::from("right");

    let mut left_node = NodeAnchor::kind("ident");
    left_node.node_bind = CaptureBinding::Named(left.clone());
    let mut right_node = NodeAnchor::kind("ident");
    right_node.node_bind = CaptureBinding::Named(right.clone());

    let mut root_node = NodeAnchor::kind("binary_expr");
    root_node.node_bind = CaptureBinding::Named(root.clone());
    root_node.node_tests = vec![NodeTest::Op(vec!["==".into(), "!=".into()])];
    root_node.node_edges = vec![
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

    let tokens = ryo_ryoql::query_tokens::factory::new(Off);
    let parser = ryo_ryoql::factory::new(tokens, PatternLibrary::empty(), Off);
    let lowerer = pattern_lower::factory::new(pattern_lowerer::factory::new(Off), Off);
    let planner = crate::factory::new(parser, lowerer, Off);
    let ryoql_plan = planner
        .lower_with_capabilities(
            r#"match root: binary_expr { left: left: ident, right: right: ident } where root.op in ["==", "!="] and root.file glob "src/**" and left.expression_key = right.expression_key; emit root;"#.into(),
            &vocab,
            node_count,
            caps,
        )
        .expect("equivalent RyoQL lowers cleanly");

    assert_eq!(built, ryoql_plan);
    assert_eq!(built.first.root.capture, CaptureMode::Project);
}

#[test]
fn sorts_inline_tests_cheapest_first() {
    let (vocab, node_count) = sample_vocab();
    let caps = full_capabilities();
    let builder = make_builder();
    let mut tok = TokenAnchor::kind("comment");
    tok.token_bind = CaptureBinding::Named("tok".into());
    tok.token_tests = vec![
        LexicalTest::Matches("TODO".into()),
        LexicalTest::Text("TODO".into()),
        LexicalTest::LineHead,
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
    wrapper_edge.path = ContextPath::ThroughAny(vec![WrapperBranchSpec {
        wrapper_tests: vec![NodeTest::LineHead],
        ..WrapperBranchSpec::field("binary_expr", "left")
    }]);

    let mut keyed_edge = ContextEdge::direct(ContextAxis::After, named_node("ident", "sib"));
    keyed_edge.key = QueryEdgeKeySpec::By {
        sibling: "sib".into(),
        owner: "n".into(),
        property: FactProperty::Text,
    };

    let mut outside_edge = ContextEdge::direct(ContextAxis::Parent, NodeAnchor::kind("module"));
    outside_edge.path = ContextPath::Outside(vec!["module".into()]);
    outside_edge.seal = EdgeSeal::Absent;

    let mut node_anchor = NodeAnchor::except(["module"]);
    node_anchor.node_bind = CaptureBinding::Named("n".into());
    node_anchor.node_tests = vec![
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
    node_anchor.node_edges = vec![
        wrapper_edge,
        keyed_edge,
        outside_edge,
        ContextEdge::direct(ContextAxis::Child, NodeAnchor::kinds(["ident"])),
        ContextEdge::direct(ContextAxis::Contains, NodeAnchor::kind("ident")),
        ContextEdge::direct(ContextAxis::Parent, NodeAnchor::kind("module")),
        ContextEdge::direct(ContextAxis::Ancestor, NodeAnchor::kind("module")),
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

    let mut ex_node = NodeAnchor::kind("ident");
    ex_node.node_bind = CaptureBinding::Named("ex".into());
    ex_node.node_tests = vec![NodeTest::Text("skip".into())];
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
                seal: EdgeSeal::Exists,
                target: Box::new(LineAnchor::any()),
            }],
        }),
        primary: "l".into(),
        extent: EmitExtent::Line,
        suppression: SuppressionPolicy::audit_comments(
            ["R1"],
            "(?P<action>disable)",
            "(?P<name>[A-Z0-9]+)",
        ),
    });
    let line_plan = builder
        .build_match(&line_spec, &vocab, node_count, caps)
        .expect("line anchor with neighbor and audit comments compiles");
    assert_eq!(line_plan.first.root.edges.len(), 1_usize);

    let mut tok = TokenAnchor::kinds(["comment"]);
    tok.token_bind = CaptureBinding::Named("t".into());
    tok.token_tests = vec![LexicalTest::Excludes("IGNORE".into())];
    tok.token_edges = vec![ContextEdge::direct(
        ContextAxis::Parent,
        ElementAnchor::kinds(["module"]),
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

    let mut extract_root = NodeAnchor::kind("binary_expr");
    extract_root.node_edges = vec![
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
    file_anchor.edges = vec![ContextEdge::direct(
        ContextAxis::Child,
        ElementAnchor::any(),
    )];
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
    unknown_field_node.node_edges = vec![ContextEdge::direct(
        ContextAxis::Field("missing_field".into()),
        NodeAnchor::kind("ident"),
    )];
    let unknown_field = QuerySpec::of(emit_arm(QueryClause::matching(unknown_field_node), "b"));
    assert!(matches!(
        builder.build_match(&unknown_field, &vocab, node_count, caps),
        Err(QueryBuildError::UnknownField(_))
    ));

    let mut wildcard_node = NodeAnchor::any();
    wildcard_node.node_bind = CaptureBinding::Named("n".into());
    let wildcard = QuerySpec::of(emit_arm(QueryClause::matching(wildcard_node), "n"));
    assert!(matches!(
        builder.build_match(&wildcard, &vocab, node_count, caps),
        Err(QueryBuildError::WildcardRootForbidden)
    ));

    let mut bad_op_node = named_node("binary_expr", "b");
    bad_op_node.node_tests = vec![NodeTest::Op(vec!["???".into()])];
    let bad_op = QuerySpec::of(emit_arm(QueryClause::matching(bad_op_node), "b"));
    assert!(matches!(
        builder.build_match(&bad_op, &vocab, node_count, caps),
        Err(QueryBuildError::InvalidOperator)
    ));

    let mut dup_cap_node = named_node("binary_expr", "dup");
    dup_cap_node.node_edges = vec![ContextEdge::direct(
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

    let mut conflicting_tok = TokenAnchor::kind("comment");
    conflicting_tok.token_bind = CaptureBinding::Named("c".into());
    conflicting_tok.token_tests = vec![
        LexicalTest::Capture("(a)".into()),
        LexicalTest::Capture("(b)".into()),
    ];
    let conflicting_cap = QuerySpec::of(emit_arm(QueryClause::matching(conflicting_tok), "c"));
    assert!(matches!(
        builder.build_match(&conflicting_cap, &vocab, node_count, caps),
        Err(QueryBuildError::ConflictingCapturePattern)
    ));

    let mut bad_struct_tok = TokenAnchor::kind("comment");
    bad_struct_tok.token_bind = CaptureBinding::Named("c".into());
    bad_struct_tok.token_edges = vec![ContextEdge::direct(
        ContextAxis::Child,
        NodeAnchor::kind("ident"),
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
    zero_line_node.node_tests = vec![NodeTest::Line(0_usize.into())];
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

    let mut bad_regex_tok = TokenAnchor::kind("comment");
    bad_regex_tok.token_bind = CaptureBinding::Named("c".into());
    bad_regex_tok.token_tests = vec![LexicalTest::Matches("[unclosed".into())];
    let bad_regex = QuerySpec::of(emit_arm(QueryClause::matching(bad_regex_tok), "c"));
    assert!(matches!(
        builder.build_match(&bad_regex, &vocab, node_count, caps),
        Err(QueryBuildError::InvalidPattern)
    ));

    let reserved_rel = MultiQuerySpec {
        extracts: vec![ExtractClauseSpec {
            clause: QueryClause::matching(named_node("ident", "n")),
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

    let mut bare_tok_anchor = TokenAnchor::any();
    bare_tok_anchor.token_bind = CaptureBinding::Named("t".into());
    let bare_tok = QuerySpec::of(emit_arm(QueryClause::matching(bare_tok_anchor), "t"));
    assert!(matches!(
        builder.build_match(&bare_tok, &vocab, node_count, caps),
        Err(QueryBuildError::UnindexableRoot)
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
    fn lower_rule(
        &self,
        _rule: &MatchRule,
        _vocabulary: &KindVocabulary,
        _node_count: Count,
        _capabilities: ProviderCapabilities,
    ) -> Result<MatchPlan, PatternFault> {
        Err(PatternFault::Element)
    }

    fn bind_clause_set(
        &self,
        _defs: RuleDefs<'_>,
        _clause: &WrittenClause,
        _extra_slots: &[WordText],
        _vocabulary: &KindVocabulary,
        _node_count: Count,
        _multi_valued_fields: MultiValuedFields,
    ) -> Result<BoundClauses, PatternFault> {
        Err(PatternFault::Element)
    }

    fn check_descendant_scans(
        &self,
        _root: &StructuralMatch,
        _vocabulary: &KindVocabulary,
        _multi_valued_fields: MultiValuedFields,
    ) -> Result<(), PatternFault> {
        Err(PatternFault::Element)
    }

    fn lower_extract_scalar(
        &self,
        _value: &WrittenValue,
        _env: &mut ConditionEnv<'_>,
    ) -> Result<LoweredScalar, PatternFault> {
        Err(PatternFault::Element)
    }

    fn resolve_slot(
        &self,
        _name: &WordText,
        _env: &mut ConditionEnv<'_>,
    ) -> Result<Count, PatternFault> {
        Err(PatternFault::Element)
    }

    fn finalize_clause(
        &self,
        _clause: MatchClause,
        _names: Vec<WordText>,
        _vocabulary: &KindVocabulary,
        _node_count: Count,
        _multi_valued_fields: MultiValuedFields,
    ) -> Result<MatchClause, PatternFault> {
        Err(PatternFault::Element)
    }
}

/// Fault-injecting `CompareLowererServicePort` proving `QueryBuildError::Compare` mapping.
struct CompareFaultStub;

impl CompareLowererServicePort for CompareFaultStub {
    fn plan_program(
        &self,
        _program: QueryProgram,
        _vocabulary: &KindVocabulary,
        _node_count: Count,
        _hosted_schemas: &[RelationSchema],
        _bindings: &ParameterBindings,
        _capabilities: ProviderCapabilities,
    ) -> Result<QueryPlan, ComparePlanError> {
        Err(ComparePlanError::MissingMatchClause)
    }

    fn lower_match_only(
        &self,
        _program: QueryProgram,
        _vocabulary: &KindVocabulary,
        _node_count: Count,
        _bindings: &ParameterBindings,
        _capabilities: ProviderCapabilities,
    ) -> Result<MatchPlan, ComparePlanError> {
        Err(ComparePlanError::MissingMatchClause)
    }

    fn validate_program(
        &self,
        _program: QueryProgram,
        _vocabulary: &KindVocabulary,
        _node_count: Count,
        _hosted_schemas: &[RelationSchema],
        _declared_params: &[ParamDefinition],
        _capabilities: ProviderCapabilities,
    ) -> Result<ValidatedQuery, ComparePlanError> {
        Err(ComparePlanError::MissingMatchClause)
    }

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
        Err(ComparePlanError::MissingMatchClause)
    }

    fn admit_compare_clause(&self, _clause: &CompareClause) -> Result<(), ComparePlanError> {
        Err(ComparePlanError::MissingMatchClause)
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

    let cmp_pat = pattern_lower::factory::new(pattern_lowerer::factory::new(Off), Off);
    let real_cmp = compare_lowerer::factory::new(cmp_pat, Off);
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
        Err(QueryBuildError::Compare(
            ComparePlanError::MissingMatchClause
        ))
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
        WrapperBranchSpec::field("binary_expr", "left"),
        WrapperBranchSpec::any_child("module"),
    ]);

    let mut right_edge = ContextEdge::direct(
        ContextAxis::Field("right".into()),
        NodeAnchor::kind("ident"),
    );
    right_edge.seal = EdgeSeal::MoreThan(QueryRepeatCount::ZERO);

    let mut elem = ElementAnchor::kind("binary_expr");
    elem.element_bind = CaptureBinding::Named("e".into());
    elem.element_tests = vec![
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
    elem.element_edges = vec![left_edge, right_edge];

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
