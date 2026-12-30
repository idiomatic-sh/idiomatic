//! Unit tests verifying Starlark binding contract, Stage-1/Stage-2 decoding, DAG loading, params, and errors.

use crate::StarlarkBindingService;
use crate::decode::atoms::schema::{DecodedFlowOperator, DecodedSyntaxProperty};
use crate::types::WireText;
use ryo::query::{
    CaptureBinding, ColumnName, CompareBindingSpec, CompareClauseSpec, CompareDistinctSpec,
    CompareEmitAnchorSpec, CompareEmitFieldSpec, ComparePredSpec, CompareValueExpr, ContextAxis,
    ContextEdge, ContextPath, DirectiveArg, EdgeSeal, EmitBound, EmitExtent, ExtractCellExpr,
    ExtractClauseSpec, ExtractColumnSpec, FactComparison, FactCondition, FactDisjunction, FactExpr,
    FactInlineTest, FactProperty, FactSeries, FileFilter, FileFlagFilter, FileTest, Flag,
    FlowOccurrence, FlowOperator, FlowSelection, FlowSelectorSpec, FlowStepOperator, GlobPattern,
    KindName, KindSelection, LineAnchor, LineEdge, LineEdgeAxis, LineNumber, LineScope,
    LiteralText, MatchQueryStage, MultiQuerySpec, NodeAnchor, NodeTest, OperatorName,
    OrderComparison, PathQuerySpec, QueryCaptureName, QueryClause, QueryEdgeKeySpec,
    QueryFieldName, QueryInt, QueryRegex, QueryRelationName, QueryRepeatCount, QuerySetting,
    QuerySpec, RegexPolarity, RuleArm, SdkRuleName, SdkSettingKey, SdkSettingValue, SetMembership,
    Shape, SuppressionPolicy, SuppressionScope, SyntaxProperty, WrapperBranchSpec,
    WrapperFieldSpec,
};
use ryo_bindings::{
    BindingError, BindingLoadRequest, BindingModule, BindingModulePath, BindingMultiLoadRequest,
    BindingParam, BindingParamFlag, BindingParamInt, BindingParamKey, BindingParamText,
    BindingParamValue, BindingRuleEntry, BindingSourceText, QueryBindingServicePort as _,
};

fn single_entry(rule: &str, path: &str, source: &str) -> BindingRuleEntry {
    BindingRuleEntry {
        rule_name: SdkRuleName(String::from(rule)),
        entry_module: BindingModule {
            path: BindingModulePath(Box::from(path)),
            source: BindingSourceText(Box::from(source)),
        },
        params: Vec::new(),
    }
}

fn load_one_stage_one(source: &str) -> Result<QuerySpec, BindingError> {
    let binding = StarlarkBindingService::create();
    let pack = binding.load_queries(BindingLoadRequest {
        entries: vec![single_entry("test/rule", "rules/test.star", source)],
        libraries: Vec::new(),
        settings: Vec::new(),
    })?;
    Ok(pack.pack_rules.into_iter().next().expect("one rule").query)
}

fn load_one_multi(source: &str) -> Result<MultiQuerySpec, BindingError> {
    let binding = StarlarkBindingService::create();
    let pack = binding.load_multi_queries(BindingMultiLoadRequest {
        entries: vec![single_entry("test/multi", "rules/multi.star", source)],
        libraries: Vec::new(),
        hosted_specs: Vec::new(),
    })?;
    Ok(pack
        .multi_rules
        .into_iter()
        .next()
        .expect("one multi rule")
        .multi_query)
}

#[test]
fn satisfies_shared_binding_contract_and_metadata() {
    let binding = StarlarkBindingService::create();
    assert_eq!(binding.adapter_id().0.as_ref(), "starlark");
    assert_eq!(binding.file_extension().0.as_ref(), ".star");
    assert_eq!(ryo_bindings::check_binding_contract(&binding), Ok(()));
}

#[test]
fn decodes_stage_one_anchors_edges_paths_and_file_filters() {
    let script = r#"
ff = file_filter(
    path_globs = ["src/**/*.rs"],
    exclude_path_globs = ["**/generated/**"],
    path_matches = ["\\.rs$"],
    path_excludes = ["_test\\.rs$"],
    path_prefixes = ["src/"],
    path_suffixes = [".rs"],
    executable = "forbidden",
    readable = "required",
    module_globs = ["core::*"],
)
root = node(
    ["binary_expr", "call_expr"],
    bind = "root", op = "+", exclude_op = ["-", "*"], tag = "infix",
    text = "a + b", text_in = ["a + b"], text_not_in = ["0 + 0"],
    starts_with = "a", not_starts_with = "_", ends_with = "b", not_ends_with = ";",
    line = 12, line_head = True,
    tests = [
        fact_text("static_name", "=", "foo"),
        fact_text_set("qualified_name", "not in", ["std::mem::drop"]),
        fact_num("numeric_value", ">=", 42),
        fact_pattern("string_decoded", "matches", "^[a-z]+$"),
        join_test("root", "static_name", "expression_key", "!="),
    ],
    fields = {
        "left": element(
            except_kinds(["comment"]),
            bind = "lhs",
            edges = [
                parent(node("*", bind = "p"), seal = "first", outside = ["function"]),
                nearest(node("block", bind = "blk"), seal = "exists", through = through("paren", "inner")),
                ancestor(
                    node("module"),
                    seal = count(1),
                    through_any = [
                        wrapper_branch("group", field = "expr", tests = [test_text("x")]),
                        wrapper_branch("cast"),
                    ],
                ),
            ],
        ),
    },
    edges = [
        child(token("ident", bind = "tok", text = "a", matches = "^[a-z]$", excludes = "^[0-9]$", capture = "([a-z])", line = 12, line_head = True), seal = more_than(0)),
        after(node("stmt", bind = "sib"), seal = "last", key = key_by("sib", "root", "static_name")),
        before(node("stmt"), seal = "absent"),
        prev(node("stmt")), next(node("stmt")), prior(node("stmt")),
        leading(token("comment")), declaration(node("let_stmt")), shadowed(node("let_stmt")),
        contains(file_anchor(bind = "f", matches = "foo", excludes = "bar", capture = "(foo)")),
    ],
)
QUERY = query(emit(clause(root, files = ff), "root"))
"#;

    let spec = load_one_stage_one(script).expect("stage-1 anchors decode");
    let RuleArm::Emit { clause, .. } = &spec.arms[0] else {
        panic!("expected Emit arm");
    };
    assert_eq!(
        clause.files,
        FileFilter {
            path_globs: vec![GlobPattern::from("src/**/*.rs")],
            exclude_path_globs: vec![GlobPattern::from("**/generated/**")],
            path_matches: vec![QueryRegex::from("\\.rs$")],
            path_excludes: vec![QueryRegex::from("_test\\.rs$")],
            path_prefixes: vec![LiteralText::from("src/")],
            path_suffixes: vec![LiteralText::from(".rs")],
            executable: FileFlagFilter::Forbidden,
            readable: FileFlagFilter::Required,
            module_globs: vec![GlobPattern::from("core::*")],
        }
    );
    let Shape::Node(root_node) = &clause.root else {
        panic!("expected Shape::Node");
    };
    assert_eq!(
        root_node.node_kinds,
        KindSelection::Only(vec![
            KindName::from("binary_expr"),
            KindName::from("call_expr"),
        ])
    );
    assert_eq!(root_node.node_tests.len(), 17);
    assert_eq!(
        root_node.node_tests[0],
        NodeTest::Fact(FactInlineTest::Text {
            property: SyntaxProperty::StaticName,
            comparison: OrderComparison::Equal,
            value: LiteralText::from("foo"),
        })
    );
    assert_eq!(
        root_node.node_tests[1],
        NodeTest::Fact(FactInlineTest::TextSet {
            property: SyntaxProperty::QualifiedName,
            membership: SetMembership::NotIn,
            values: vec![LiteralText::from("std::mem::drop")],
        })
    );
    assert_eq!(
        root_node.node_tests[2],
        NodeTest::Fact(FactInlineTest::Number {
            property: SyntaxProperty::NumericValue,
            comparison: OrderComparison::AtLeast,
            value: QueryInt::from(42),
        })
    );
    assert_eq!(
        root_node.node_tests[3],
        NodeTest::Fact(FactInlineTest::Pattern {
            property: SyntaxProperty::StringDecoded,
            polarity: RegexPolarity::Matches,
            pattern: QueryRegex::from("^[a-z]+$"),
        })
    );
    assert_eq!(
        root_node.node_tests[6],
        NodeTest::Op(vec![OperatorName::from("+")])
    );
    assert_eq!(
        root_node.node_tests[15],
        NodeTest::Line(LineNumber::from(12))
    );
    assert_eq!(root_node.node_tests[16], NodeTest::LineHead);

    let field_edge = &root_node.node_edges[10];
    assert_eq!(
        field_edge.axis,
        ContextAxis::Field(QueryFieldName::from("left"))
    );
    let Shape::Element(elem) = &field_edge.target else {
        panic!("expected Shape::Element");
    };
    assert_eq!(
        elem.element_kinds,
        KindSelection::Except(vec![KindName::from("comment")])
    );
    assert_eq!(
        elem.element_edges[0].path,
        ContextPath::Outside(vec![KindName::from("function")])
    );
    assert_eq!(
        elem.element_edges[1].path,
        ContextPath::Through {
            wrapper_kind: KindName::from("paren"),
            field: QueryFieldName::from("inner"),
        }
    );
    assert_eq!(
        elem.element_edges[2].path,
        ContextPath::ThroughAny(vec![
            WrapperBranchSpec {
                wrapper_kind: KindName::from("group"),
                wrapper_field: WrapperFieldSpec::Field(QueryFieldName::from("expr")),
                wrapper_tests: vec![NodeTest::Text(LiteralText::from("x"))],
            },
            WrapperBranchSpec {
                wrapper_kind: KindName::from("cast"),
                wrapper_field: WrapperFieldSpec::Any,
                wrapper_tests: Vec::new(),
            },
        ])
    );
    assert_eq!(
        root_node.node_edges[1].key,
        QueryEdgeKeySpec::By {
            sibling: QueryCaptureName::from("sib"),
            owner: QueryCaptureName::from("root"),
            property: FactProperty::Fact(SyntaxProperty::StaticName),
        }
    );
    let Shape::File(file_anchor) = &root_node.node_edges[9].target else {
        panic!("expected Shape::File");
    };
    assert_eq!(
        file_anchor.tests,
        vec![
            FileTest::Matches(QueryRegex::from("foo")),
            FileTest::Excludes(QueryRegex::from("bar")),
            FileTest::Capture(QueryRegex::from("(foo)")),
        ]
    );
}

#[test]
fn decodes_stage_one_facts_series_paths_lines_extents_suppressions_and_arms() {
    let script = r#"
c1 = clause(
    node("binary_expr", bind = "root", fields = {"left": node("ident", bind = "lhs"), "right": node("ident", bind = "tok")}),
    where = [
        cond(prop("root", "text"), "=", literal("a + b")),
        cond(fact("lhs", "expression_key"), "!=", concat(lower(strip_prefix(strip_suffix(prop("tok", "text"), "_"), "_")), natural_key(between("lhs", "tok")))),
        cond(char_len(leading_gap("lhs")), "<=", add(sub(num(10), num(2)), count_matches(trailing_gap("tok"), "\\s+"))),
        cond(distinct_matches(prop("root", "file_module"), "[a-z]+"), ">", ancestor_count("lhs", ["block"])),
        cond(child_count("root", "ident"), ">=", first_in_file(prev_in_file(prior_count_in_file(count_in_file(num(1)))))),
        cond(maximum(series_diff(series_start("lhs"), series_col("tok", "numeric_value"))), "<", distinct_count(series_prior_max(series_start("lhs"), series_value(prop("lhs", "line"))))),
        cond(tuple_expr([prop("root", "file"), prop("root", "op")]), "in", tuple_set([["a.rs", "+"]])),
        cond(prop("root", "file"), "glob", literal("src/*.rs")),
        cond(prop("root", "file"), "not_glob", literal("tests/*.rs")),
        cond(prop("root", "text"), "in", text_set(["a + b"])),
        cond(path_void(), "=", num(0)),
        cond(path_before(["return_stmt"], "expr", "block"), "=", num(1)),
        cond(path_count("present", [flow_selector(["bin_expr"], operators = [flow_step_op(0, "==")], selection = 0), flow_selector("ident", selection = "all")]), ">=", num(1)),
    ],
    or_groups = [
        or_group([
            [cond(prop("root", "line"), ">", num(0))],
            [cond(prop("root", "end_line"), "<=", num(999)), cond(prop("root", "column"), ">=", num(1))],
        ]),
    ],
)
line_clause = clause(
    line_anchor(
        scope = outside(["string"]),
        bind = "ln",
        matches = "TODO",
        edges = [
            line_edge("prev", line_anchor(scope = inside(["comment"]), bind = "prev_ln"), seal = "exists"),
            line_edge("next", line_anchor(bind = "next_ln"), seal = "absent"),
        ],
    )
)
QUERY = query([
    emit(c1, "root", extent = bounds(line_start_of("root"), next_line_of("lhs")), suppress = suppress_scoped("clippy::foo", scope = suppress_binding("p"))),
    emit(line_clause, "ln", extent = "line", suppress = suppress_comments(["R1"], "^// ryo:(?P<action>same)", "R[0-9]+")),
    emit(line_clause, "ln", extent = span_to("prev_ln"), suppress = audit_comments("R2", "^// ryo:(?P<action>same)", "R[0-9]+")),
    emit(line_clause, "ln", extent = keyed("ln"), suppress = suppress_scoped("allow_all", scope = "finding")),
    emit(line_clause, "ln", extent = bounds(start_of("ln"), end_of("ln"))),
    exclude(line_clause, "ln"),
    exclude_keyed(line_clause, "ln", "prev_ln"),
    exclude_span(line_clause, "ln", "next_ln"),
])
"#;

    let spec = load_one_stage_one(script).expect("stage-1 facts & arms decode");
    assert_eq!(spec.arms.len(), 8);
    let RuleArm::Emit {
        clause,
        primary,
        extent,
        suppression,
    } = &spec.arms[0]
    else {
        panic!("expected Emit arm");
    };
    assert_eq!(*primary, QueryCaptureName::from("root"));
    assert_eq!(
        *extent,
        EmitExtent::Bounds(
            EmitBound::LineStart(QueryCaptureName::from("root")),
            EmitBound::NextLine(QueryCaptureName::from("lhs")),
        )
    );
    assert_eq!(
        *suppression,
        SuppressionPolicy::Scoped {
            argument: DirectiveArg::from("clippy::foo"),
            scope: SuppressionScope::Binding(QueryCaptureName::from("p")),
        }
    );
    assert_eq!(
        clause.conditions[5],
        FactCondition {
            lhs: FactExpr::Maximum(FactSeries::Difference(
                Box::new(FactSeries::Start(QueryCaptureName::from("lhs"))),
                Box::new(FactSeries::Column(
                    QueryCaptureName::from("tok"),
                    SyntaxProperty::NumericValue,
                )),
            )),
            op: FactComparison::Less,
            rhs: FactExpr::DistinctCount(FactSeries::PriorMax(
                Box::new(FactSeries::Start(QueryCaptureName::from("lhs"))),
                Box::new(FactSeries::Value(Box::new(FactExpr::Read(
                    QueryCaptureName::from("lhs"),
                    FactProperty::Line,
                )))),
            )),
        }
    );
    assert_eq!(
        clause.conditions[12],
        FactCondition {
            lhs: FactExpr::Path(PathQuerySpec::Count {
                test: FlowOccurrence::Present,
                selectors: vec![
                    FlowSelectorSpec {
                        selector_kinds: vec![KindName::from("bin_expr")],
                        selector_operators: vec![FlowStepOperator {
                            step_index: QueryRepeatCount::from(0),
                            operator: FlowOperator::Equal,
                        }],
                        selector_mode: FlowSelection::At(QueryRepeatCount::from(0)),
                    },
                    FlowSelectorSpec {
                        selector_kinds: vec![KindName::from("ident")],
                        selector_operators: Vec::new(),
                        selector_mode: FlowSelection::All,
                    },
                ],
            }),
            op: FactComparison::AtLeast,
            rhs: FactExpr::Number(QueryInt::from(1)),
        }
    );
    assert_eq!(
        clause.or_groups[0],
        FactDisjunction {
            branches: vec![
                vec![FactCondition {
                    lhs: FactExpr::Read(QueryCaptureName::from("root"), FactProperty::Line),
                    op: FactComparison::Greater,
                    rhs: FactExpr::Number(QueryInt::from(0)),
                }],
                vec![
                    FactCondition {
                        lhs: FactExpr::Read(QueryCaptureName::from("root"), FactProperty::EndLine),
                        op: FactComparison::AtMost,
                        rhs: FactExpr::Number(QueryInt::from(999)),
                    },
                    FactCondition {
                        lhs: FactExpr::Read(QueryCaptureName::from("root"), FactProperty::Column),
                        op: FactComparison::AtLeast,
                        rhs: FactExpr::Number(QueryInt::from(1)),
                    },
                ],
            ],
        }
    );
    let RuleArm::Emit {
        clause: ln_clause,
        extent: ln_extent,
        suppression: ln_suppress,
        ..
    } = &spec.arms[1]
    else {
        panic!("expected second Emit arm");
    };
    assert_eq!(*ln_extent, EmitExtent::Line);
    assert_eq!(
        *ln_suppress,
        SuppressionPolicy::Comments {
            rules: vec![LiteralText::from("R1")],
            directive: QueryRegex::from("^// ryo:(?P<action>same)"),
            entry: QueryRegex::from("R[0-9]+"),
        }
    );
    let Shape::Line(line_anchor) = &ln_clause.root else {
        panic!("expected Shape::Line");
    };
    assert_eq!(
        line_anchor.edges[0],
        LineEdge {
            axis: LineEdgeAxis::Prev,
            seal: EdgeSeal::Exists,
            target: Box::new(LineAnchor {
                scope: LineScope::Inside(vec![KindName::from("comment")]),
                tests: Vec::new(),
                edges: Vec::new(),
                bind: CaptureBinding::Named(QueryCaptureName::from("prev_ln")),
            }),
        }
    );
    assert!(matches!(spec.arms[5], RuleArm::Exclude { .. }));
    assert!(matches!(spec.arms[6], RuleArm::ExcludeKeyed { .. }));
    assert!(matches!(spec.arms[7], RuleArm::ExcludeSpan { .. }));
}

#[test]
fn decodes_stage_two_extract_and_wraps_stage_one_query() {
    let script = r#"
c = clause(node("import_stmt", bind = "imp", fields = {"path": node("string", bind = "p")}))
ext = extract(
    c,
    "imports",
    [
        col_scalar("from_file", prop("imp", "file")),
        col_scalar("target", fact("p", "string_decoded")),
        col_span("loc", "imp"),
        col_hull("full_loc", "imp", "p"),
    ],
    suppress = suppress_scoped("allow_cycle"),
)
MULTI_QUERY = multi_query(match = query(emit(c, "imp")), extracts = [ext])
"#;

    let multi = load_one_multi(script).expect("stage-2 extract decodes");
    assert!(matches!(multi.match_query, MatchQueryStage::Present(_)));
    assert_eq!(
        multi.extracts,
        vec![ExtractClauseSpec {
            clause: QueryClause {
                root: Shape::Node(Box::new(NodeAnchor {
                    node_kinds: KindSelection::Only(vec![KindName::from("import_stmt")]),
                    node_tests: Vec::new(),
                    node_edges: vec![ContextEdge {
                        axis: ContextAxis::Field(QueryFieldName::from("path")),
                        path: ContextPath::Direct,
                        seal: EdgeSeal::Exists,
                        key: QueryEdgeKeySpec::Auto,
                        target: Shape::Node(Box::new(NodeAnchor {
                            node_kinds: KindSelection::Only(vec![KindName::from("string")]),
                            node_tests: Vec::new(),
                            node_edges: Vec::new(),
                            node_bind: CaptureBinding::Named(QueryCaptureName::from("p")),
                        })),
                    }],
                    node_bind: CaptureBinding::Named(QueryCaptureName::from("imp")),
                })),
                files: FileFilter::any(),
                conditions: Vec::new(),
                or_groups: Vec::new(),
            },
            relation: QueryRelationName::from("imports"),
            columns: vec![
                ExtractColumnSpec {
                    name: ColumnName::from("from_file"),
                    expr: ExtractCellExpr::Scalar(FactExpr::Read(
                        QueryCaptureName::from("imp"),
                        FactProperty::File,
                    )),
                },
                ExtractColumnSpec {
                    name: ColumnName::from("target"),
                    expr: ExtractCellExpr::Scalar(FactExpr::Read(
                        QueryCaptureName::from("p"),
                        FactProperty::Fact(SyntaxProperty::StringDecoded),
                    )),
                },
                ExtractColumnSpec {
                    name: ColumnName::from("loc"),
                    expr: ExtractCellExpr::SlotSpan(QueryCaptureName::from("imp")),
                },
                ExtractColumnSpec {
                    name: ColumnName::from("full_loc"),
                    expr: ExtractCellExpr::HullSpan(
                        QueryCaptureName::from("imp"),
                        QueryCaptureName::from("p"),
                    ),
                },
            ],
            suppression: SuppressionPolicy::Scoped {
                argument: DirectiveArg::from("allow_cycle"),
                scope: SuppressionScope::Finding,
            },
        }]
    );

    let wrapped = load_one_multi(r#"QUERY = query(emit(clause(node("ident", bind = "x")), "x"))"#)
        .expect("stage-1 auto-wrap");
    assert!(matches!(wrapped.match_query, MatchQueryStage::Present(_)));
    assert_eq!(wrapped.extracts, Vec::new());
    assert_eq!(wrapped.compares, Vec::new());
}

#[test]
fn decodes_stage_two_compare_predicates_and_all_value_ops() {
    let script = r#"
text_pred = cmp_or(
    cmp_true(),
    cmp_cond(
        cmp_concat(
            cmp_lower(cmp_strip_prefix(cmp_strip_suffix(cmp_capture(col("a", "target"), "(.*)"), ".rs"), "./")),
            cmp_natural_key(cmp_text("v1")),
        ),
        "in",
        cmp_text_set(["modv1"]),
    ),
)
num_pred = cmp_cond(
    cmp_add(cmp_sub(cmp_char_len(col("a", "target")), cmp_num(1)), cmp_num(2)),
    "in",
    cmp_num_set([3, 4]),
)
tuple_pred = cmp_cond(
    cmp_tuple([col("a", "from_file"), col("a", "target")]),
    "not in",
    cmp_tuple_set([["a.rs", "b.rs"]]),
)
subqueries = cmp_and(
    cmp_exists(binding("b", "imports"), cmp_cond(col("b", "from_file"), "=", col("a", "target"))),
    cmp_and(
        cmp_not_exists(binding("c", "imports"), cmp_cond(col("c", "target"), "=", cmp_text("ignore"))),
        cmp_and(
            cmp_count(binding("d", "imports"), cmp_true(), ">=", cmp_num(1), distinct = "target"),
            cmp_and(
                cmp_count(binding("e", "imports"), cmp_true(), "<", cmp_num(9)),
                cmp_cyclic("imports", "from_file", "target", col("a", "target"), col("a", "from_file")),
            ),
        ),
    ),
)
MULTI_QUERY = multi_query(compares = [
    compare(
        [binding("a", "imports")],
        cmp_and(text_pred, cmp_and(num_pred, cmp_and(tuple_pred, subqueries))),
        "a",
        "loc",
        fields = [
            cmp_field("target", col("a", "target")),
            ("from", col("a", "from_file")),
            ["kind", cmp_text("cycle")],
        ],
    ),
])
"#;

    let multi = load_one_multi(script).expect("stage-2 compare decodes");
    assert_eq!(multi.match_query, MatchQueryStage::Absent);
    assert_eq!(multi.compares.len(), 1);
    let clause = &multi.compares[0];
    assert_eq!(
        clause.compare_bindings,
        vec![CompareBindingSpec {
            alias: QueryCaptureName::from("a"),
            relation: QueryRelationName::from("imports"),
        }]
    );
    assert_eq!(
        clause.compare_anchor,
        CompareEmitAnchorSpec {
            alias: QueryCaptureName::from("a"),
            column: ColumnName::from("loc"),
        }
    );
    assert_eq!(
        clause.compare_fields,
        vec![
            CompareEmitFieldSpec {
                name: ColumnName::from("target"),
                expr: CompareValueExpr::Column {
                    alias: QueryCaptureName::from("a"),
                    column: ColumnName::from("target"),
                },
            },
            CompareEmitFieldSpec {
                name: ColumnName::from("from"),
                expr: CompareValueExpr::Column {
                    alias: QueryCaptureName::from("a"),
                    column: ColumnName::from("from_file"),
                },
            },
            CompareEmitFieldSpec {
                name: ColumnName::from("kind"),
                expr: CompareValueExpr::Text(LiteralText::from("cycle")),
            },
        ]
    );
    assert!(matches!(
        clause.compare_predicate,
        ComparePredSpec::And(_, _)
    ));
    assert_eq!(
        CompareDistinctSpec::DistinctColumn(ColumnName::from("target")),
        CompareDistinctSpec::DistinctColumn(ColumnName::from("target"))
    );
    assert_eq!(CompareClauseSpec::clone(clause), *clause);
}

#[test]
fn resolves_diamond_library_dag() {
    let binding = StarlarkBindingService::create();
    let base_lib = BindingModule {
        path: BindingModulePath(Box::from("lib/base.star")),
        source: BindingSourceText(Box::from(
            r#"def ident_anchor(name): return node("ident", bind = "id", text = name)"#,
        )),
    };
    let mid_left = BindingModule {
        path: BindingModulePath(Box::from("lib/left.star")),
        source: BindingSourceText(Box::from(
            r#"
load("lib/base.star", "ident_anchor")
def call_of(name):
    return node("call", bind = "c", fields = {"callee": ident_anchor(name)})
"#,
        )),
    };
    let mid_right = BindingModule {
        path: BindingModulePath(Box::from("lib/right.star")),
        source: BindingSourceText(Box::from(
            r#"
load("lib/base.star", "ident_anchor")
def banned_name():
    return "eval"
"#,
        )),
    };
    let entry = single_entry(
        "dag/rule",
        "rules/dag.star",
        r#"
load("lib/left.star", "call_of")
load("lib/right.star", "banned_name")
QUERY = query(emit(clause(call_of(banned_name())), "c"))
"#,
    );
    let pack = binding
        .load_queries(BindingLoadRequest {
            entries: vec![entry],
            libraries: vec![mid_left, mid_right, base_lib],
            settings: vec![QuerySetting {
                setting_key: SdkSettingKey(String::from("mode")),
                setting_value: SdkSettingValue(String::from("strict")),
            }],
        })
        .expect("diamond DAG loads cleanly");
    assert_eq!(pack.pack_rules.len(), 1);
    assert_eq!(pack.pack_settings.len(), 1);
}

#[test]
fn refuses_cyclic_and_unknown_library_imports() {
    let binding = StarlarkBindingService::create();
    let trivial = single_entry(
        "r/trivial",
        "rules/trivial.star",
        r#"QUERY = query(emit(clause(node("ident", bind = "x")), "x"))"#,
    );
    let cyc_a = BindingModule {
        path: BindingModulePath(Box::from("lib/a.star")),
        source: BindingSourceText(Box::from(r#"load("lib/b.star", "B")"#)),
    };
    let cyc_b = BindingModule {
        path: BindingModulePath(Box::from("lib/b.star")),
        source: BindingSourceText(Box::from(r#"load("lib/a.star", "A")"#)),
    };
    assert_eq!(
        binding.load_queries(BindingLoadRequest {
            entries: vec![trivial.clone()],
            libraries: vec![cyc_a, cyc_b],
            settings: Vec::new(),
        }),
        Err(BindingError::CyclicImport)
    );
    let self_cyc = BindingModule {
        path: BindingModulePath(Box::from("lib/self.star")),
        source: BindingSourceText(Box::from(r#"load("lib/self.star", "X")"#)),
    };
    assert_eq!(
        binding.load_queries(BindingLoadRequest {
            entries: vec![trivial.clone()],
            libraries: vec![self_cyc],
            settings: Vec::new(),
        }),
        Err(BindingError::CyclicImport)
    );
    let unknown_entry = binding.load_queries(BindingLoadRequest {
        entries: vec![single_entry(
            "unk/r",
            "rules/unk.star",
            "load(\"lib/missing.star\", \"x\")\nQUERY = query(emit(clause(node(\"ident\", bind = \"x\")), \"x\"))",
        )],
        libraries: Vec::new(),
        settings: Vec::new(),
    });
    assert!(matches!(unknown_entry, Err(BindingError::UnknownImport(_))));
    let bad_lib = BindingModule {
        path: BindingModulePath(Box::from("lib/bad.star")),
        source: BindingSourceText(Box::from(r#"load("lib/ghost.star", "g")"#)),
    };
    let unknown_lib = binding.load_queries(BindingLoadRequest {
        entries: vec![trivial],
        libraries: vec![bad_lib],
        settings: Vec::new(),
    });
    assert!(matches!(unknown_lib, Err(BindingError::UnknownImport(_))));
}

#[test]
fn injects_all_five_binding_param_value_variants() {
    let binding = StarlarkBindingService::create();
    let mut entry = single_entry(
        "params/all",
        "rules/params.star",
        r#"
assert_ok = (
    params["name"] == "danger"
    and params["limit"] == 5000000000
    and params["strict"] == True
    and params["relaxed"] == False
    and params["allow"] == ["alpha", "beta"]
    and params["lines"] == [1, 2, 3]
)
if not assert_ok:
    fail("params mismatch")

QUERY = query(emit(
    clause(
        node("ident", bind = "x", text = params["name"], text_not_in = params["allow"], line = params["lines"][1]),
        where = [cond(prop("x", "line"), "<", num(params["limit"]))],
    ),
    "x",
))
"#,
    );
    entry.params = vec![
        BindingParam {
            key: BindingParamKey(Box::from("name")),
            value: BindingParamValue::Text(BindingParamText(Box::from("danger"))),
        },
        BindingParam {
            key: BindingParamKey(Box::from("limit")),
            value: BindingParamValue::Number(BindingParamInt(5_000_000_000_i64)),
        },
        BindingParam {
            key: BindingParamKey(Box::from("strict")),
            value: BindingParamValue::Flag(BindingParamFlag(Flag::Raised)),
        },
        BindingParam {
            key: BindingParamKey(Box::from("relaxed")),
            value: BindingParamValue::Flag(BindingParamFlag(Flag::Lowered)),
        },
        BindingParam {
            key: BindingParamKey(Box::from("allow")),
            value: BindingParamValue::TextList(vec![
                BindingParamText(Box::from("alpha")),
                BindingParamText(Box::from("beta")),
            ]),
        },
        BindingParam {
            key: BindingParamKey(Box::from("lines")),
            value: BindingParamValue::NumberList(vec![
                BindingParamInt(1_i64),
                BindingParamInt(2_i64),
                BindingParamInt(3_i64),
            ]),
        },
    ];
    let pack = binding
        .load_queries(BindingLoadRequest {
            entries: vec![entry],
            libraries: Vec::new(),
            settings: Vec::new(),
        })
        .expect("all 5 param types inject cleanly");
    assert_eq!(pack.pack_rules.len(), 1);
}

#[test]
fn reports_evaluation_and_invalid_export_errors() {
    assert!(matches!(
        load_one_stage_one("QUERY = ("),
        Err(BindingError::Evaluation(_))
    ));
    assert!(matches!(
        load_one_stage_one(r#"fail("boom")"#),
        Err(BindingError::Evaluation(_))
    ));
    assert!(matches!(
        load_one_stage_one("X = 1"),
        Err(BindingError::InvalidExport(_))
    ));
    assert!(matches!(
        load_one_multi("X = 1"),
        Err(BindingError::InvalidExport(_))
    ));
    assert!(matches!(
        load_one_stage_one("QUERY = 123"),
        Err(BindingError::InvalidExport(_))
    ));
    assert!(matches!(
        load_one_stage_one(
            r#"QUERY = query(emit(clause(node("a", bind = "a", edges = [child(node("b"), through = through("p", "f"), outside = ["x"])])), "a"))"#
        ),
        Err(BindingError::InvalidExport(_))
    ));
    assert!(matches!(
        load_one_stage_one(
            r#"QUERY = query(emit(clause(line_anchor(bind = "l", edges = [line_edge("prev", node("a"))])), "l"))"#
        ),
        Err(BindingError::InvalidExport(_))
    ));
}

#[test]
fn covers_all_41_syntax_properties() {
    let all_props = [
        ("expression_key", SyntaxProperty::ExpressionKey),
        ("expression_pure", SyntaxProperty::ExpressionPure),
        ("numeric_radix", SyntaxProperty::NumericRadix),
        ("numeric_value", SyntaxProperty::NumericValue),
        ("numeric_digits", SyntaxProperty::NumericDigits),
        ("numeric_suffix", SyntaxProperty::NumericSuffix),
        ("numeric_float", SyntaxProperty::NumericFloat),
        ("range_start", SyntaxProperty::RangeStart),
        ("numeric_order", SyntaxProperty::NumericOrder),
        ("range_end", SyntaxProperty::RangeEnd),
        ("static_name", SyntaxProperty::StaticName),
        ("qualified_name", SyntaxProperty::QualifiedName),
        ("numeric_exact", SyntaxProperty::NumericExact),
        ("string_decoded", SyntaxProperty::StringDecoded),
        ("string_raw", SyntaxProperty::StringRaw),
        ("string_escaped", SyntaxProperty::StringEscaped),
        ("decoration_target", SyntaxProperty::DecorationTarget),
        ("decoration_arguments", SyntaxProperty::DecorationArguments),
        ("decoration_item", SyntaxProperty::DecorationItem),
        ("binding_id", SyntaxProperty::BindingId),
        ("binding_kind", SyntaxProperty::BindingKind),
        ("binding_state", SyntaxProperty::BindingState),
        ("binding_access", SyntaxProperty::BindingAccess),
        ("binding_reads", SyntaxProperty::BindingReads),
        ("binding_writes", SyntaxProperty::BindingWrites),
        ("scope_id", SyntaxProperty::ScopeId),
        ("flow_reachable", SyntaxProperty::FlowReachable),
        ("flow_implicit_return", SyntaxProperty::FlowImplicitReturn),
        ("pattern_status", SyntaxProperty::PatternStatus),
        ("pattern_flags", SyntaxProperty::PatternFlags),
        ("pattern_character", SyntaxProperty::PatternCharacter),
        ("pattern_class", SyntaxProperty::PatternClass),
        ("binding_depth", SyntaxProperty::BindingDepth),
        ("binding_value_reads", SyntaxProperty::BindingValueReads),
        ("binding_declaration", SyntaxProperty::BindingDeclaration),
        ("flow_path", SyntaxProperty::FlowPath),
        ("pattern_sequence", SyntaxProperty::PatternSequence),
        ("pattern_issue", SyntaxProperty::PatternIssue),
        ("pattern_reference", SyntaxProperty::PatternReference),
        ("binding_target", SyntaxProperty::BindingTarget),
        ("constant_key", SyntaxProperty::ConstantKey),
    ];
    assert_eq!(all_props.len(), 41);
    for (name, expected) in all_props {
        let decoded = DecodedSyntaxProperty::try_from(WireText(name))
            .expect("valid syntax property")
            .0;
        assert_eq!(decoded, expected);
    }
}

#[test]
fn covers_all_49_flow_operators() {
    let all_ops = [
        ("", FlowOperator::Absent),
        ("||", FlowOperator::LogicalOr),
        ("&&", FlowOperator::LogicalAnd),
        ("??", FlowOperator::NullishCoalescing),
        ("==", FlowOperator::Equal),
        ("!=", FlowOperator::NotEqual),
        ("===", FlowOperator::StrictEqual),
        ("!==", FlowOperator::StrictNotEqual),
        ("<", FlowOperator::Less),
        ("<=", FlowOperator::LessEqual),
        (">", FlowOperator::Greater),
        (">=", FlowOperator::GreaterEqual),
        ("+", FlowOperator::Add),
        ("-", FlowOperator::Sub),
        ("*", FlowOperator::Mul),
        ("/", FlowOperator::Div),
        ("%", FlowOperator::Rem),
        ("**", FlowOperator::Exp),
        ("&", FlowOperator::BitAnd),
        ("|", FlowOperator::BitOr),
        ("^", FlowOperator::BitXor),
        ("<<", FlowOperator::ShiftLeft),
        (">>", FlowOperator::ShiftRight),
        (">>>", FlowOperator::UnsignedShiftRight),
        ("in", FlowOperator::In),
        ("instanceof", FlowOperator::Instanceof),
        ("=", FlowOperator::Assign),
        ("+=", FlowOperator::AddAssign),
        ("-=", FlowOperator::SubAssign),
        ("*=", FlowOperator::MulAssign),
        ("/=", FlowOperator::DivAssign),
        ("%=", FlowOperator::RemAssign),
        ("**=", FlowOperator::ExpAssign),
        ("<<=", FlowOperator::ShiftLeftAssign),
        (">>=", FlowOperator::ShiftRightAssign),
        (">>>=", FlowOperator::UnsignedShiftRightAssign),
        ("&=", FlowOperator::BitAndAssign),
        ("|=", FlowOperator::BitOrAssign),
        ("^=", FlowOperator::BitXorAssign),
        ("||=", FlowOperator::LogicalOrAssign),
        ("&&=", FlowOperator::LogicalAndAssign),
        ("??=", FlowOperator::NullishCoalescingAssign),
        ("!", FlowOperator::Not),
        ("~", FlowOperator::BitNot),
        ("typeof", FlowOperator::Typeof),
        ("void", FlowOperator::Void),
        ("delete", FlowOperator::Delete),
        ("++", FlowOperator::Increment),
        ("--", FlowOperator::Decrement),
    ];
    assert_eq!(all_ops.len(), 49);
    for (spelling, expected) in all_ops {
        let decoded = DecodedFlowOperator::try_from(WireText(spelling))
            .expect("valid flow operator")
            .0;
        assert_eq!(decoded, expected);
    }
}
