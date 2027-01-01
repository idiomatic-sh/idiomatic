//! Round-2 adversarial regression tests covering R2-P0-09 through R2-P0-16 and R2-P1-10.

use super::super as support;
use super::super::super::errors::{ExecError, PlanCompileError};
use super::super::super::interface::CompareServicePort as _;
use super::super::super::schema::{EvalCell, EvalRow, RelationSet};
use ryo_language::{Count, KindBits};
use ryo_plan::compare_plan::types::{
    CompareBindingPlan, CompareCellType, CompareClause, CompareColumnRef, CompareComparison,
    CompareEmitAnchor, CompareEmitWitness, CompareExpr, ComparePlan, ComparePredicate,
    ExtractClause, ExtractColumnPlan, ExtractExpr, ExtractPlan, RelationColumnSchema,
    RelationSchema,
};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EmissionPolicy, LineSpatialFilter, MatchClause, MatchElement,
    MatchExtent, MatchValue, StructuralMatch,
};
use ryo_plan::query_builder::errors::QueryBuildError;
use ryo_plan::query_builder::schema::{
    CompareBindingSpec, CompareClauseSpec, CompareDistinctSpec, ComparePredSpec, CompareValueExpr,
};
use ryo_plan::query_builder::types::FactComparison;
use ryo_plan::query_builder::types::OrderComparison;
use ryo_relations::cells::types::Integer;
use ryo_relations::description::types::WordText;

fn make_two_binding_plan(predicate: ComparePredicate) -> ComparePlan {
    ComparePlan {
        clauses: vec![CompareClause {
            bindings: vec![
                CompareBindingPlan {
                    alias: WordText::from("left"),
                    relation: WordText::from("rel_a"),
                },
                CompareBindingPlan {
                    alias: WordText::from("right"),
                    relation: WordText::from("rel_b"),
                },
            ],
            predicate,
            anchor: CompareEmitAnchor::FileColumn(CompareColumnRef {
                binding: Count(0_usize),
                column: Count(0_usize),
                cell_type: CompareCellType::File,
            }),
            witness: CompareEmitWitness::Absent,
            fields: Vec::new(),
        }],
    }
}

/// R2-P0-11: planner and operator compiler both reject disconnected and cancelling Cartesian joins.
#[test]
fn rejects_unbounded_and_cancelling_cartesian_joins_at_plan_and_compile_time() {
    let schemas = [
        support::rel_schema(
            "rel_a",
            &[
                ("file", CompareCellType::File),
                ("val", CompareCellType::Number),
            ],
        ),
        support::rel_schema(
            "rel_b",
            &[
                ("file", CompareCellType::File),
                ("val", CompareCellType::Number),
            ],
        ),
    ];
    let svc = support::make_compare_service();
    let lr_bindings = || {
        vec![
            CompareBindingSpec::bind("left", "rel_a"),
            CompareBindingSpec::bind("right", "rel_b"),
        ]
    };

    for (label, clause) in [
        (
            "left.val < right.val",
            CompareClauseSpec::clause(
                lr_bindings(),
                support::cmp_pred(
                    CompareValueExpr::col("left", "val"),
                    FactComparison::Less,
                    CompareValueExpr::col("right", "val"),
                ),
                "left",
                "file",
            ),
        ),
        (
            "unfiltered cross product",
            CompareClauseSpec::clause(lr_bindings(), ComparePredSpec::True, "left", "file"),
        ),
        (
            "left.val - left.val = right.val - right.val",
            CompareClauseSpec::clause(
                lr_bindings(),
                ComparePredSpec::eq(
                    CompareValueExpr::Subtract(
                        Box::new(CompareValueExpr::col("left", "val")),
                        Box::new(CompareValueExpr::col("left", "val")),
                    ),
                    CompareValueExpr::Subtract(
                        Box::new(CompareValueExpr::col("right", "val")),
                        Box::new(CompareValueExpr::col("right", "val")),
                    ),
                ),
                "left",
                "file",
            ),
        ),
        (
            "not exists (right.val > left.val)",
            CompareClauseSpec::clause(
                vec![CompareBindingSpec::bind("left", "rel_a")],
                ComparePredSpec::not_exists(
                    CompareBindingSpec::bind("right", "rel_b"),
                    support::cmp_pred(
                        CompareValueExpr::col("right", "val"),
                        FactComparison::Greater,
                        CompareValueExpr::col("left", "val"),
                    ),
                ),
                "left",
                "file",
            ),
        ),
        (
            "count(right.val > left.val) > 0",
            CompareClauseSpec::clause(
                vec![CompareBindingSpec::bind("left", "rel_a")],
                ComparePredSpec::count(
                    CompareBindingSpec::bind("right", "rel_b"),
                    CompareDistinctSpec::AllRows,
                    support::cmp_pred(
                        CompareValueExpr::col("right", "val"),
                        FactComparison::Greater,
                        CompareValueExpr::col("left", "val"),
                    ),
                    OrderComparison::Greater,
                    CompareValueExpr::int(0),
                ),
                "left",
                "file",
            ),
        ),
    ] {
        assert_eq!(
            support::try_plan_compare(clause, &schemas),
            Err(QueryBuildError::UnboundedScanOrJoin),
            "planner rejects unbounded join: {label}"
        );
    }

    let a_val = CompareExpr::Column(CompareColumnRef {
        binding: Count(0_usize),
        column: Count(1_usize),
        cell_type: CompareCellType::Number,
    });
    let b_val = CompareExpr::Column(CompareColumnRef {
        binding: Count(1_usize),
        column: Count(1_usize),
        cell_type: CompareCellType::Number,
    });

    assert_eq!(
        svc.compile(&[make_two_binding_plan(ComparePredicate::Compare(
            CompareComparison {
                left_expr: a_val.clone(),
                operator: Comparison::Less,
                right_expr: b_val.clone(),
            }
        ))])
        .unwrap_err(),
        PlanCompileError::UnboundedJoin,
        "compiler rejects non-equi multi-relation join"
    );
    assert_eq!(
        svc.compile(&[make_two_binding_plan(ComparePredicate::Compare(
            CompareComparison {
                left_expr: CompareExpr::Subtract(
                    Box::new(a_val.clone()),
                    Box::new(a_val.clone()),
                ),
                operator: Comparison::Equal,
                right_expr: CompareExpr::Subtract(
                    Box::new(b_val.clone()),
                    Box::new(b_val.clone()),
                ),
            }
        ))])
        .unwrap_err(),
        PlanCompileError::UnboundedJoin,
        "compiler rejects a.val - a.val = b.val - b.val"
    );
    assert_eq!(
        svc.compile(&[make_two_binding_plan(ComparePredicate::Compare(
            CompareComparison {
                left_expr: CompareExpr::Subtract(
                    Box::new(CompareExpr::Add(
                        Box::new(a_val.clone()),
                        Box::new(CompareExpr::Number(Integer::from(1_i64))),
                    )),
                    Box::new(a_val),
                ),
                operator: Comparison::Equal,
                right_expr: CompareExpr::Subtract(
                    Box::new(CompareExpr::Add(
                        Box::new(b_val.clone()),
                        Box::new(CompareExpr::Number(Integer::from(1_i64))),
                    )),
                    Box::new(b_val),
                ),
            }
        ))])
        .unwrap_err(),
        PlanCompileError::UnboundedJoin,
        "compiler rejects (a.val + 1) - a.val = (b.val + 1) - b.val"
    );
}

/// R2-P0-10: `or` with two `count(...)` subqueries MUST build each index ONCE (never per row).
#[test]
fn hoisted_or_subqueries_build_indexes_once_and_scale_linearly() {
    let schemas = [
        support::rel_schema(
            "host.items",
            &[
                ("file", CompareCellType::File),
                ("group", CompareCellType::Text),
            ],
        ),
        support::rel_schema(
            "host.limits",
            &[
                ("group", CompareCellType::Text),
                ("min-count", CompareCellType::Number),
                ("max-count", CompareCellType::Number),
            ],
        ),
    ];
    let peer_group_eq = || {
        ComparePredSpec::eq(
            CompareValueExpr::col("peer", "group"),
            CompareValueExpr::col("lim", "group"),
        )
    };
    let clause = CompareClauseSpec::clause(
        vec![CompareBindingSpec::bind("lim", "host.limits")],
        ComparePredSpec::disjunction(
            ComparePredSpec::count(
                CompareBindingSpec::bind("peer", "host.items"),
                CompareDistinctSpec::AllRows,
                peer_group_eq(),
                OrderComparison::Less,
                CompareValueExpr::col("lim", "min-count"),
            ),
            ComparePredSpec::count(
                CompareBindingSpec::bind("peer", "host.items"),
                CompareDistinctSpec::AllRows,
                peer_group_eq(),
                OrderComparison::Greater,
                CompareValueExpr::col("lim", "max-count"),
            ),
        ),
        "lim",
        "group",
    );
    let plan = support::plan_compare(clause, &schemas);
    let svc = support::make_compare_service();
    let prog = svc
        .compile(&[plan])
        .expect("compile hoisted OR count query");

    let n = 5_000_usize;
    let item_rows: Vec<EvalRow> = (0_usize..n)
        .map(|idx| {
            let file = format!("f{idx}");
            let grp = format!("g{idx}");
            support::row(vec![support::file_cell(&file), support::text(&grp)])
        })
        .collect();
    let limit_rows: Vec<EvalRow> = (0_usize..n)
        .map(|idx| {
            let grp = format!("g{idx}");
            // Group 0 violates min-count (1 < 2); all others are within [1, 1].
            let min_c = if idx == 0_usize { 2_i64 } else { 1_i64 };
            support::row(vec![
                support::text(&grp),
                EvalCell::Number(min_c),
                EvalCell::Number(1_i64),
            ])
        })
        .collect();
    let tables = [
        support::table("host.items", &["file", "group"], item_rows),
        support::table(
            "host.limits",
            &["group", "min-count", "max-count"],
            limit_rows,
        ),
    ];

    let (hits, stats) = support::execute_program_with_stats(&prog, &tables)
        .expect("execute 5000x5000 hoisted OR query");
    assert_eq!(
        stats.subquery_builds, 2_usize,
        "each count(...) inside OR built exactly ONCE (never 2 * 5000)"
    );
    assert_eq!(hits.len(), 1_usize, "only group g0 violates min-count");
    assert_eq!(hits[0].file.as_ref(), "g0", "correct violating group");
}

/// R2-P0-11: unreferenced right-hand binding collapses to a deduplicated semi-join.
#[test]
fn unreferenced_right_binding_executes_as_deduplicated_semi_join() {
    let schemas = [
        support::rel_schema(
            "left_rows",
            &[
                ("file", CompareCellType::File),
                ("key", CompareCellType::Text),
            ],
        ),
        support::rel_schema("right_rows", &[("key", CompareCellType::Text)]),
    ];
    let clause = CompareClauseSpec::clause(
        vec![
            CompareBindingSpec::bind("a", "left_rows"),
            CompareBindingSpec::bind("b", "right_rows"),
        ],
        ComparePredSpec::eq(
            CompareValueExpr::col("a", "key"),
            CompareValueExpr::col("b", "key"),
        ),
        "a",
        "file",
    );
    let plan = support::plan_compare(clause, &schemas);
    let svc = support::make_compare_service();
    let prog = svc.compile(&[plan]).expect("compile semi-join query");

    let n = 1_500_usize;
    let left_data: Vec<EvalRow> = (0_usize..n)
        .map(|idx| {
            let fname = format!("f{idx:04}");
            support::row(vec![support::file_cell(&fname), support::text("same_key")])
        })
        .collect();
    let right_data: Vec<EvalRow> = vec![support::row(vec![support::text("same_key")]); n];
    let tables = [
        support::table("left_rows", &["file", "key"], left_data),
        support::table("right_rows", &["key"], right_data),
    ];
    let hits = svc.execute(&prog, &tables).expect("execute semi-join").0;
    assert_eq!(
        hits.len(),
        n,
        "all 1500 left rows emitted without 2.25M pair blowup"
    );
}

fn cyclic_subquery_fixture() -> ([RelationSchema; 2], [RelationSet; 2]) {
    let schemas = [
        support::rel_schema(
            "nodes",
            &[
                ("file", CompareCellType::File),
                ("id", CompareCellType::Text),
            ],
        ),
        support::rel_schema(
            "edges",
            &[
                ("src", CompareCellType::Text),
                ("dst", CompareCellType::Text),
            ],
        ),
    ];
    let tables = [
        support::table(
            "nodes",
            &["file", "id"],
            vec![
                support::row(vec![support::file_cell("loop"), support::text("s")]),
                support::row(vec![support::file_cell("dag"), support::text("x")]),
            ],
        ),
        support::table(
            "edges",
            &["src", "dst"],
            vec![
                support::row(vec![support::text("s"), support::text("s")]),
                support::row(vec![support::text("x"), support::text("y")]),
            ],
        ),
    ];
    (schemas, tables)
}

/// R2-P0-12: `cyclic(...)` inside `exists`, `not exists`, and `count` is clause-order independent.
#[test]
fn nested_cyclic_in_subqueries_is_independent_of_clause_order() {
    let (schemas, tables) = cyclic_subquery_fixture();
    let cyclic_edge_pred = || ComparePredSpec::Cyclic {
        edge_relation: "edges".into(),
        src_column: "src".into(),
        dst_column: "dst".into(),
        from_expr: CompareValueExpr::col("e", "src"),
        to_expr: CompareValueExpr::col("e", "dst"),
    };
    let edge_join_cyclic = || {
        ComparePredSpec::conjunction(
            ComparePredSpec::eq(
                CompareValueExpr::col("e", "src"),
                CompareValueExpr::col("n", "id"),
            ),
            cyclic_edge_pred(),
        )
    };
    let c_exists = || {
        CompareClauseSpec::clause(
            vec![CompareBindingSpec::bind("n", "nodes")],
            ComparePredSpec::exists(CompareBindingSpec::bind("e", "edges"), edge_join_cyclic()),
            "n",
            "file",
        )
    };
    let c_not_exists = CompareClauseSpec::clause(
        vec![CompareBindingSpec::bind("n", "nodes")],
        ComparePredSpec::not_exists(CompareBindingSpec::bind("e", "edges"), edge_join_cyclic()),
        "n",
        "file",
    );
    let c_count = CompareClauseSpec::clause(
        vec![CompareBindingSpec::bind("n", "nodes")],
        ComparePredSpec::count(
            CompareBindingSpec::bind("e", "edges"),
            CompareDistinctSpec::AllRows,
            edge_join_cyclic(),
            OrderComparison::Greater,
            CompareValueExpr::int(0),
        ),
        "n",
        "file",
    );
    let c_direct = CompareClauseSpec::clause(
        vec![CompareBindingSpec::bind("e", "edges")],
        cyclic_edge_pred(),
        "e",
        "src",
    );
    let svc = support::make_compare_service();

    // Order A: subquery clause executes FIRST (alone) — SCC must already be prepared!
    let prog_first = svc
        .compile(&[support::plan_compare(c_exists(), &schemas)])
        .expect("compile exists-cyclic alone");
    let hits_first = svc
        .execute(&prog_first, &tables)
        .expect("execute exists-cyclic alone")
        .0;
    let files_first: Vec<&str> = hits_first.iter().map(|hit| hit.file.as_ref()).collect();
    assert_eq!(
        files_first,
        vec!["loop"],
        "self-loop detected when clause is first"
    );

    // Order B: preceded by an unrelated direct cyclic clause — results MUST be identical!
    let prog_second = svc
        .compile(&[
            support::plan_compare(c_direct, &schemas),
            support::plan_compare(c_exists(), &schemas),
        ])
        .expect("compile direct + exists-cyclic");
    let hits_second = svc
        .execute(&prog_second, &tables)
        .expect("execute direct + exists-cyclic")
        .0;
    let files_second: Vec<&str> = hits_second
        .iter()
        .filter(|hit| hit.rule.0 == 1_usize)
        .map(|hit| hit.file.as_ref())
        .collect();
    assert_eq!(
        files_first, files_second,
        "exists(cyclic) result identical regardless of clause order"
    );

    // `not exists` containing `cyclic` executing first: only DAG node survives.
    let prog_ne = svc
        .compile(&[support::plan_compare(c_not_exists, &schemas)])
        .expect("compile not-exists-cyclic");
    let hits_ne = svc
        .execute(&prog_ne, &tables)
        .expect("execute not-exists-cyclic")
        .0;
    let files_ne: Vec<&str> = hits_ne.iter().map(|hit| hit.file.as_ref()).collect();
    assert_eq!(
        files_ne,
        vec!["dag"],
        "not-exists(cyclic) keeps only acyclic node"
    );

    // `count` containing `cyclic` executing first: only self-loop node has count > 0.
    let prog_cnt = svc
        .compile(&[support::plan_compare(c_count, &schemas)])
        .expect("compile count-cyclic");
    let hits_cnt = svc
        .execute(&prog_cnt, &tables)
        .expect("execute count-cyclic")
        .0;
    let files_cnt: Vec<&str> = hits_cnt.iter().map(|hit| hit.file.as_ref()).collect();
    assert_eq!(
        files_cnt,
        vec!["loop"],
        "count(cyclic) detects self-loop when first"
    );
}

/// R2-P0-13: reject missing relations, duplicate relations, and wrong anchor cell types.
#[test]
fn rejects_missing_duplicate_relations_and_wrong_anchor_types() {
    let schemas = [
        support::rel_schema(
            "exports",
            &[
                ("file", CompareCellType::File),
                ("sym", CompareCellType::Text),
            ],
        ),
        support::rel_schema(
            "imports",
            &[
                ("file", CompareCellType::File),
                ("sym", CompareCellType::Text),
            ],
        ),
        support::rel_schema("spans", &[("loc", CompareCellType::Span)]),
    ];
    let svc = support::make_compare_service();

    let c_anti = CompareClauseSpec::clause(
        vec![CompareBindingSpec::bind("exp", "exports")],
        ComparePredSpec::not_exists(
            CompareBindingSpec::bind("imp", "imports"),
            ComparePredSpec::eq(
                CompareValueExpr::col("imp", "sym"),
                CompareValueExpr::col("exp", "sym"),
            ),
        ),
        "exp",
        "file",
    );
    let prog_anti = svc
        .compile(&[support::plan_compare(c_anti, &schemas)])
        .expect("compile antijoin");
    let only_exports = [support::table(
        "exports",
        &["file", "sym"],
        vec![support::row(vec![
            support::file_cell("a"),
            support::text("fn_a"),
        ])],
    )];
    assert_eq!(
        svc.execute(&prog_anti, &only_exports),
        Err(ExecError::MissingRelation),
        "omitted relation rejected loudly"
    );

    let dup_tables = [
        support::table("exports", &["file", "sym"], Vec::new()),
        support::table("exports", &["file", "sym"], Vec::new()),
        support::table("imports", &["file", "sym"], Vec::new()),
    ];
    assert_eq!(
        svc.execute(&prog_anti, &dup_tables),
        Err(ExecError::DuplicateRelation),
        "duplicate relation table rejected loudly"
    );

    let c_span = CompareClauseSpec::clause(
        vec![CompareBindingSpec::bind("s", "spans")],
        ComparePredSpec::True,
        "s",
        "loc",
    );
    let prog_span = svc
        .compile(&[support::plan_compare(c_span, &schemas)])
        .expect("compile span anchor");
    let bad_span_table = [support::table(
        "spans",
        &["loc"],
        vec![support::row(vec![support::file_cell("a")])],
    )];
    assert_eq!(
        svc.execute(&prog_span, &bad_span_table),
        Err(ExecError::InvalidAnchorCell),
        "file cell cannot silently satisfy a SpanColumn anchor"
    );

    let c_file = CompareClauseSpec::clause(
        vec![CompareBindingSpec::bind("e", "exports")],
        ComparePredSpec::True,
        "e",
        "file",
    );
    let prog_file = svc
        .compile(&[support::plan_compare(c_file, &schemas)])
        .expect("compile file anchor");
    let bad_file_table = [support::table(
        "exports",
        &["file", "sym"],
        vec![support::row(vec![
            support::span_cell("a", 0_u32, 4_u32),
            support::text("x"),
        ])],
    )];
    assert_eq!(
        svc.execute(&prog_file, &bad_file_table),
        Err(ExecError::InvalidAnchorCell),
        "span cell cannot silently satisfy a FileColumn anchor"
    );
}

/// R2-P0-13: reject unknown extract relation references and reserved `files` extraction targets.
#[test]
fn rejects_unknown_and_reserved_extract_relations() {
    let svc = support::make_compare_service();
    let dummy_matcher = MatchClause {
        root: StructuralMatch {
            element: MatchElement::Node,
            kinds: vec![KindBits(1_u16)],
            tests: Vec::new(),
            line_spatial: LineSpatialFilter::Any,
            capture: CaptureMode::Project,
            edges: Vec::new(),
        },
        extent: MatchExtent::Single,
        conditions: Vec::new(),
        or_groups: Vec::new(),
        suppression: EmissionPolicy::Unconditional,
    };
    let bad_extract = ExtractPlan {
        clauses: vec![ExtractClause {
            matcher: dummy_matcher.clone(),
            relation: WordText::from("ghost_rel"),
            columns: vec![ExtractColumnPlan {
                name: WordText::from("c"),
                cell_type: CompareCellType::Text,
                expr: ExtractExpr::Scalar(MatchValue::Bytes(WordText::from("v"))),
            }],
        }],
        schemas: vec![RelationSchema {
            name: WordText::from("real_rel"),
            columns: vec![RelationColumnSchema {
                name: WordText::from("c"),
                cell_type: CompareCellType::Text,
            }],
        }],
    };
    assert_eq!(
        svc.compile_extract_with_capabilities(&[], support::test_caps(), &bad_extract)
            .unwrap_err(),
        PlanCompileError::UnknownRelation,
        "unknown extract relation rejected loudly"
    );

    let files_extract = ExtractPlan {
        clauses: vec![ExtractClause {
            matcher: dummy_matcher,
            relation: WordText::from("files"),
            columns: vec![ExtractColumnPlan {
                name: WordText::from("c"),
                cell_type: CompareCellType::Text,
                expr: ExtractExpr::Scalar(MatchValue::Bytes(WordText::from("v"))),
            }],
        }],
        schemas: vec![RelationSchema {
            name: WordText::from("files"),
            columns: vec![RelationColumnSchema {
                name: WordText::from("c"),
                cell_type: CompareCellType::Text,
            }],
        }],
    };
    assert_eq!(
        svc.compile_extract_with_capabilities(&[], support::test_caps(), &files_extract)
            .unwrap_err(),
        PlanCompileError::ReservedRelation,
        "reserved files relation rejected in compile_extract"
    );
}

fn tuple_ordering_table() -> [RelationSet; 1] {
    [support::table(
        "pairs",
        &["file", "a", "b", "name"],
        vec![
            support::row(vec![
                support::file_cell("0_9"),
                EvalCell::Number(0),
                EvalCell::Number(9),
                support::text("a"),
            ]),
            support::row(vec![
                support::file_cell("1_0"),
                EvalCell::Number(1),
                EvalCell::Number(0),
                support::text("b"),
            ]),
            support::row(vec![
                support::file_cell("1_1"),
                EvalCell::Number(1),
                EvalCell::Number(1),
                support::text("c"),
            ]),
            support::row(vec![
                support::file_cell("1_2"),
                EvalCell::Number(1),
                EvalCell::Number(2),
                support::text("d"),
            ]),
            support::row(vec![
                support::file_cell("2_0"),
                EvalCell::Number(2),
                EvalCell::Number(0),
                support::text("e"),
            ]),
        ],
    )]
}

/// R2-P0-16: lexicographic tuple `<`/`<=`/`>`/`>=`, empty glob list, and explicit `EvalCell::Absent`.
#[test]
fn tuple_ordering_empty_glob_list_and_absent_values_match_semantics() {
    let schemas = [support::rel_schema(
        "pairs",
        &[
            ("file", CompareCellType::File),
            ("a", CompareCellType::Number),
            ("b", CompareCellType::Number),
            ("name", CompareCellType::Text),
        ],
    )];
    let svc = support::make_compare_service();
    let pairs_plan = |predicate: ComparePredicate| ComparePlan {
        clauses: vec![CompareClause {
            bindings: vec![CompareBindingPlan {
                alias: WordText::from("p"),
                relation: WordText::from("pairs"),
            }],
            predicate,
            anchor: CompareEmitAnchor::FileColumn(CompareColumnRef {
                binding: Count(0_usize),
                column: Count(0_usize),
                cell_type: CompareCellType::File,
            }),
            witness: CompareEmitWitness::Absent,
            fields: Vec::new(),
        }],
    };
    let pair_tuple_cmp = |operator: Comparison, rhs_a: i64, rhs_b: i64| {
        pairs_plan(ComparePredicate::Compare(CompareComparison {
            left_expr: CompareExpr::Tuple(vec![
                CompareExpr::Column(CompareColumnRef {
                    binding: Count(0_usize),
                    column: Count(1_usize),
                    cell_type: CompareCellType::Number,
                }),
                CompareExpr::Column(CompareColumnRef {
                    binding: Count(0_usize),
                    column: Count(2_usize),
                    cell_type: CompareCellType::Number,
                }),
            ]),
            operator,
            right_expr: CompareExpr::Tuple(vec![
                CompareExpr::Number(Integer::from(rhs_a)),
                CompareExpr::Number(Integer::from(rhs_b)),
            ]),
        }))
    };

    // Lexicographic tuple comparisons: `(2, 0) < (1, 0)` MUST be FALSE; `(1, 0) <= (1, 0)` MUST be TRUE!
    let prog_tup = svc
        .compile(&[
            pair_tuple_cmp(Comparison::Less, 1, 1),
            pair_tuple_cmp(Comparison::AtMost, 1, 0),
            pair_tuple_cmp(Comparison::Greater, 1, 1),
            pair_tuple_cmp(Comparison::AtLeast, 1, 1),
        ])
        .expect("compile tuple comparisons");
    let tbl = tuple_ordering_table();
    let hits = svc
        .execute(&prog_tup, &tbl)
        .expect("execute tuple comparisons")
        .0;
    let by_rule = |ord: usize| -> Vec<&str> {
        hits.iter()
            .filter(|hit| hit.rule.0 == ord)
            .map(|hit| hit.file.as_ref())
            .collect()
    };
    assert_eq!(
        by_rule(0),
        vec!["0_9", "1_0"],
        "(a,b) < (1,1) lexicographic"
    );
    assert_eq!(
        by_rule(1),
        vec!["0_9", "1_0"],
        "(a,b) <= (1,0) includes equal tuple"
    );
    assert_eq!(
        by_rule(2),
        vec!["1_2", "2_0"],
        "(a,b) > (1,1) lexicographic"
    );
    assert_eq!(
        by_rule(3),
        vec!["1_1", "1_2", "2_0"],
        "(a,b) >= (1,1) includes equal"
    );

    // Empty glob list: positive `glob` matches NOTHING; `not glob` matches ALL rows!
    let empty_glob_plan = |operator: Comparison| {
        pairs_plan(ComparePredicate::Compare(CompareComparison {
            left_expr: CompareExpr::Column(CompareColumnRef {
                binding: Count(0_usize),
                column: Count(0_usize),
                cell_type: CompareCellType::File,
            }),
            operator,
            right_expr: CompareExpr::TextSet(Vec::new()),
        }))
    };
    let prog_glob = svc
        .compile(&[
            empty_glob_plan(Comparison::Glob),
            empty_glob_plan(Comparison::NotGlob),
        ])
        .expect("compile empty glob list");
    let glob_hits = svc
        .execute(&prog_glob, &tbl)
        .expect("execute empty glob list")
        .0;
    assert_eq!(
        glob_hits.iter().filter(|hit| hit.rule.0 == 0).count(),
        0_usize,
        "empty glob list matches NOTHING"
    );
    assert_eq!(
        glob_hits.iter().filter(|hit| hit.rule.0 == 1).count(),
        5_usize,
        "not glob empty list matches all rows"
    );

    // Absent emit value: failed `strip_prefix` emits `EvalCell::Absent` (NEVER empty string!).
    let mut c_absent = CompareClauseSpec::clause(
        vec![CompareBindingSpec::bind("p", "pairs")],
        ComparePredSpec::conjunction(
            ComparePredSpec::eq(CompareValueExpr::col("p", "a"), CompareValueExpr::int(1)),
            ComparePredSpec::eq(CompareValueExpr::col("p", "b"), CompareValueExpr::int(0)),
        ),
        "p",
        "file",
    );
    c_absent.compare_fields.push(support::emit_field(
        "stripped",
        CompareValueExpr::StripPrefix(
            Box::new(CompareValueExpr::col("p", "name")),
            "missing_".into(),
        ),
    ));
    let prog_absent = svc
        .compile(&[support::plan_compare(c_absent, &schemas)])
        .expect("compile absent emit");
    let absent_hits = svc
        .execute(&prog_absent, &tbl)
        .expect("execute absent emit")
        .0;
    assert_eq!(absent_hits.len(), 1_usize, "one matching row");
    assert_eq!(
        absent_hits[0].cells.as_ref(),
        &[(Box::from("stripped"), EvalCell::Absent)],
        "missing expression emits EvalCell::Absent, never empty Text"
    );
}
