//! Round-3 adversarial regression tests for R2-P0-11 (constant captures, semi-joins, dedup,
//! bounded bucket/product budgets) and R2-P0-13 (`ExtractProgram::build_tables` error reporting).

use super::super as support;
use super::super::super::errors::{CompareCompileError, CompareExecError};
use super::super::super::interface::CompareServicePort;
use super::super::super::schema::{CompareCell, CompareRow, ExtractedRow};
use ryo_language::{Count, KindBits};
use ryo_plan::compare_plan::types::{
    CompareBindingPlan, CompareCellType, CompareClause, CompareColumnRef, CompareComparison,
    CompareEmitAnchor, CompareExpr, ComparePlan, ComparePredicate, ExtractClause,
    ExtractColumnPlan, ExtractExpr, ExtractPlan, RelationColumnSchema, RelationSchema,
};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EmissionPolicy, MatchClause, MatchElement, MatchExtent, MatchValue,
    StructuralMatch,
};
use ryo_plan::query_builder::types::{
    CompareBindingSpec, CompareClauseSpec, CompareDistinctSpec, ComparePredSpec, CompareValueExpr,
    FactComparison, OrderComparison,
};
use ryo_relations::description::types::WordText;

fn lr_schemas() -> [RelationSchema; 2] {
    [
        support::rel_schema(
            "left_rows",
            &[
                ("file", CompareCellType::File),
                ("k", CompareCellType::Text),
                ("n", CompareCellType::Number),
            ],
        ),
        support::rel_schema(
            "right_rows",
            &[
                ("file", CompareCellType::File),
                ("k", CompareCellType::Text),
                ("n", CompareCellType::Number),
            ],
        ),
    ]
}

/// R2-P0-11: physical compiler independently rejects constant-output regex capture join keys.
#[test]
fn round3_rejects_constant_capture_join_keys() {
    let svc = support::make_compare_service();
    let a_file = CompareExpr::Column(CompareColumnRef {
        binding: Count(0_usize),
        column: Count(0_usize),
        cell_type: CompareCellType::File,
    });
    let b_file = CompareExpr::Column(CompareColumnRef {
        binding: Count(1_usize),
        column: Count(0_usize),
        cell_type: CompareCellType::File,
    });
    let const_cap_plan = ComparePlan {
        clauses: vec![CompareClause {
            bindings: vec![
                CompareBindingPlan {
                    alias: WordText::from("a"),
                    relation: WordText::from("left_rows"),
                },
                CompareBindingPlan {
                    alias: WordText::from("b"),
                    relation: WordText::from("right_rows"),
                },
            ],
            predicate: ComparePredicate::Compare(CompareComparison {
                left_expr: CompareExpr::Capture(Box::new(a_file), WordText::from("^()")),
                operator: Comparison::Equal,
                right_expr: CompareExpr::Capture(Box::new(b_file), WordText::from("^()")),
            }),
            anchor: CompareEmitAnchor::FileColumn(CompareColumnRef {
                binding: Count(0_usize),
                column: Count(0_usize),
                cell_type: CompareCellType::File,
            }),
            fields: Vec::new(),
        }],
    };
    assert_eq!(
        svc.compile(&[const_cap_plan]).unwrap_err(),
        CompareCompileError::UnboundedJoin,
        "physical compiler rejects constant-output capture(file, \"^()\") join key"
    );
}

fn make_keyed_rows(prefix: &str, key: &str, num: i64, count: usize) -> Vec<CompareRow> {
    (0_usize..count)
        .map(|idx| {
            support::row(vec![
                support::file_cell(&format!("{prefix}{idx:04}")),
                support::text(key),
                CompareCell::Number(num),
            ])
        })
        .collect()
}

fn lr_inner_clause() -> CompareClauseSpec {
    let mut clause = CompareClauseSpec::clause(
        vec![
            CompareBindingSpec::bind("a", "left_rows"),
            CompareBindingSpec::bind("b", "right_rows"),
        ],
        ComparePredSpec::eq(
            CompareValueExpr::col("a", "k"),
            CompareValueExpr::col("b", "k"),
        ),
        "a",
        "file",
    );
    clause.compare_fields.push(support::emit_field(
        "other",
        CompareValueExpr::col("b", "file"),
    ));
    clause
}

fn lr_filtered_semi_clause() -> CompareClauseSpec {
    CompareClauseSpec::clause(
        vec![
            CompareBindingSpec::bind("a", "left_rows"),
            CompareBindingSpec::bind("b", "right_rows"),
        ],
        ComparePredSpec::conjunction(
            ComparePredSpec::eq(
                CompareValueExpr::col("a", "k"),
                CompareValueExpr::col("b", "k"),
            ),
            support::cmp_pred(
                CompareValueExpr::col("a", "n"),
                FactComparison::Less,
                CompareValueExpr::col("b", "n"),
            ),
        ),
        "a",
        "file",
    )
}

fn lr_residual_sub_pred(op: FactComparison) -> ComparePredSpec {
    ComparePredSpec::conjunction(
        ComparePredSpec::eq(
            CompareValueExpr::col("b", "k"),
            CompareValueExpr::col("a", "k"),
        ),
        support::cmp_pred(
            CompareValueExpr::col("b", "n"),
            op,
            CompareValueExpr::col("a", "n"),
        ),
    )
}

/// R2-P0-11: filtered semi-joins early-break, dedup collapses chain blowup, `GroupCount` keeps exact multiplicity.
#[test]
fn round3_semi_join_dedup_and_group_count_multiplicity() {
    let schemas = lr_schemas();
    let svc = support::make_compare_service();

    let prog_semi = svc
        .compile(&[support::plan_compare(lr_filtered_semi_clause(), &schemas)])
        .expect("compile filtered semi-join");
    let semi_hits = svc
        .execute(
            &prog_semi,
            &[
                support::table(
                    "left_rows",
                    &["file", "k", "n"],
                    make_keyed_rows("l", "same", 1, 200),
                ),
                support::table(
                    "right_rows",
                    &["file", "k", "n"],
                    make_keyed_rows("r", "same", 2, 200),
                ),
            ],
        )
        .expect("execute filtered semi-join")
        .0;
    assert_eq!(
        semi_hits.len(),
        200_usize,
        "filtered semi-join emits 200 rows, not 40,000"
    );

    let c_cnt = CompareClauseSpec::clause(
        vec![CompareBindingSpec::bind("a", "left_rows")],
        ComparePredSpec::count(
            CompareBindingSpec::bind("b", "right_rows"),
            CompareDistinctSpec::AllRows,
            lr_residual_sub_pred(FactComparison::Greater),
            OrderComparison::Equal,
            CompareValueExpr::int(3),
        ),
        "a",
        "file",
    );
    let prog_cnt = svc
        .compile(&[support::plan_compare(c_cnt, &schemas)])
        .expect("compile residual group-count");
    let cnt_hits = svc
        .execute(
            &prog_cnt,
            &[
                support::table(
                    "left_rows",
                    &["file", "k", "n"],
                    vec![support::row(vec![
                        support::file_cell("a"),
                        support::text("g"),
                        CompareCell::Number(1_i64),
                    ])],
                ),
                support::table(
                    "right_rows",
                    &["file", "k", "n"],
                    vec![
                        support::row(vec![
                            support::file_cell("dup"),
                            support::text("g"),
                            CompareCell::Number(5_i64)
                        ]);
                        3
                    ],
                ),
            ],
        )
        .expect("execute residual group-count")
        .0;
    assert_eq!(
        cnt_hits.len(),
        1_usize,
        "deduped bucket preserves exact AllRows multiplicity of 3"
    );

    assert_round3_three_way_dedup_chain(&svc);
}

fn assert_round3_three_way_dedup_chain(svc: &impl CompareServicePort) {
    let chain_schemas = [
        support::rel_schema("rel_a", &[("k", CompareCellType::Text)]),
        support::rel_schema(
            "rel_b",
            &[("k", CompareCellType::Text), ("m", CompareCellType::Text)],
        ),
        support::rel_schema(
            "rel_c",
            &[
                ("file", CompareCellType::File),
                ("m", CompareCellType::Text),
            ],
        ),
    ];
    let c_chain = CompareClauseSpec::clause(
        vec![
            CompareBindingSpec::bind("a", "rel_a"),
            CompareBindingSpec::bind("b", "rel_b"),
            CompareBindingSpec::bind("c", "rel_c"),
        ],
        ComparePredSpec::conjunction(
            ComparePredSpec::eq(
                CompareValueExpr::col("a", "k"),
                CompareValueExpr::col("b", "k"),
            ),
            ComparePredSpec::eq(
                CompareValueExpr::col("b", "m"),
                CompareValueExpr::col("c", "m"),
            ),
        ),
        "c",
        "file",
    );
    let prog_chain = svc
        .compile(&[support::plan_compare(c_chain, &chain_schemas)])
        .expect("compile 3-way chain");
    let chain_hits = svc
        .execute(
            &prog_chain,
            &[
                support::table(
                    "rel_a",
                    &["k"],
                    vec![support::row(vec![support::text("k0")]); 600],
                ),
                support::table(
                    "rel_b",
                    &["k", "m"],
                    vec![support::row(vec![support::text("k0"), support::text("m0")]); 600],
                ),
                support::table(
                    "rel_c",
                    &["file", "m"],
                    (0_usize..600_usize)
                        .map(|idx| {
                            support::row(vec![
                                support::file_cell(&format!("c{idx}")),
                                support::text("m0"),
                            ])
                        })
                        .collect(),
                ),
            ],
        )
        .expect("deduplicated 3-way chain executes without explosion")
        .0;
    assert_eq!(
        chain_hits.len(),
        600_usize,
        "all 600 target files emitted cleanly"
    );
}

/// R2-P0-11: degenerate runtime repeated-key inner joins and residual subqueries hit `JoinExplosion`.
#[test]
fn round3_enforces_join_and_bucket_explosion_budget() {
    let schemas = lr_schemas();
    let svc = support::make_compare_service();

    let prog_inner = svc
        .compile(&[support::plan_compare(lr_inner_clause(), &schemas)])
        .expect("compile inner join");
    let big_left: Vec<CompareRow> = (0_usize..600_usize)
        .map(|idx| {
            support::row(vec![
                support::file_cell(&format!("a{idx}")),
                support::text("same"),
                CompareCell::Number(1_i64),
            ])
        })
        .collect();
    let big_right: Vec<CompareRow> = (0_usize..600_usize)
        .map(|idx| {
            support::row(vec![
                support::file_cell(&format!("b{idx}")),
                support::text("same"),
                CompareCell::Number(1_i64),
            ])
        })
        .collect();
    assert_eq!(
        svc.execute(
            &prog_inner,
            &[
                support::table("left_rows", &["file", "k", "n"], big_left),
                support::table("right_rows", &["file", "k", "n"], big_right),
            ],
        ),
        Err(CompareExecError::JoinExplosion),
        "degenerate 600x600 runtime constant-key inner join fails with JoinExplosion"
    );

    let c_sub = CompareClauseSpec::clause(
        vec![CompareBindingSpec::bind("a", "left_rows")],
        ComparePredSpec::exists(
            CompareBindingSpec::bind("b", "right_rows"),
            lr_residual_sub_pred(FactComparison::Less),
        ),
        "a",
        "file",
    );
    let prog_sub = svc
        .compile(&[support::plan_compare(c_sub, &schemas)])
        .expect("compile residual exists");
    let sub_left: Vec<CompareRow> = (0_usize..750_usize)
        .map(|idx| {
            support::row(vec![
                support::file_cell(&format!("s{idx}")),
                support::text("same"),
                CompareCell::Number(1_i64),
            ])
        })
        .collect();
    let sub_right: Vec<CompareRow> = (0_usize..750_usize)
        .map(|idx| {
            support::row(vec![
                support::file_cell(&format!("t{idx}")),
                support::text("same"),
                CompareCell::Number(5_i64),
            ])
        })
        .collect();
    assert_eq!(
        svc.execute(
            &prog_sub,
            &[
                support::table("left_rows", &["file", "k", "n"], sub_left),
                support::table("right_rows", &["file", "k", "n"], sub_right),
            ],
        ),
        Err(CompareExecError::JoinExplosion),
        "degenerate 750x750 residual subquery bucket fails with JoinExplosion"
    );
}

/// R2-P0-13: `ExtractProgram::build_tables` returns typed errors on invalid index or wrong width.
#[test]
fn round3_build_tables_rejects_invalid_relation_index_and_width() {
    let svc = support::make_compare_service();
    let plan = ExtractPlan {
        clauses: vec![ExtractClause {
            matcher: MatchClause {
                root: StructuralMatch {
                    element: MatchElement::Node,
                    kinds: vec![KindBits(1_u16)],
                    tests: Vec::new(),
                    line_spatial: ryo_plan::pattern_plan::types::LineSpatialFilter::Any,
                    capture: CaptureMode::Project,
                    edges: Vec::new(),
                },
                extent: MatchExtent::Single,
                conditions: Vec::new(),
                or_groups: Vec::new(),
                suppression: EmissionPolicy::Unconditional,
            },
            relation: WordText::from("items"),
            columns: vec![ExtractColumnPlan {
                name: WordText::from("name"),
                cell_type: CompareCellType::Text,
                expr: ExtractExpr::Scalar(MatchValue::Bytes(WordText::from("v"))),
            }],
        }],
        schemas: vec![RelationSchema {
            name: WordText::from("items"),
            columns: vec![RelationColumnSchema {
                name: WordText::from("name"),
                cell_type: CompareCellType::Text,
            }],
        }],
    };
    let prog = svc
        .compile_extract_with_capabilities(&[], support::test_caps(), &plan)
        .expect("compile extract");
    let bad_index = [ExtractedRow {
        relation_index: 99_usize,
        row: support::row(vec![support::text("x")]),
    }];
    assert_eq!(
        svc.build_relation_sets(&prog, &bad_index),
        Err(CompareExecError::InvalidRelationIndex),
        "out-of-bounds relation_index returns InvalidRelationIndex"
    );
    let bad_width = [ExtractedRow {
        relation_index: 0_usize,
        row: support::row(Vec::new()),
    }];
    assert_eq!(
        svc.build_relation_sets(&prog, &bad_width),
        Err(CompareExecError::ColumnOutOfBounds),
        "mismatched row width returns ColumnOutOfBounds"
    );
    let good = [ExtractedRow {
        relation_index: 0_usize,
        row: support::row(vec![support::text("ok")]),
    }];
    let tables = svc
        .build_relation_sets(&prog, &good)
        .expect("valid rows build cleanly")
        .0;
    assert_eq!(tables.len(), 1_usize, "one relation table");
    assert_eq!(tables[0].rows.len(), 1_usize, "one valid row");
}

/// R2-P0-11 (Round 4): exact O(N) probe counts for repeated-key semi-join, reversed semi-join,
/// `count(...)`, and `exists(...)`, plus tightened per-key fanout `JoinExplosion` on inner cross-products.
#[test]
fn round4_repeated_key_semi_join_and_count_measure_exact_linear_probes() {
    let schemas = lr_schemas();
    let svc = support::make_compare_service();
    let n = 1_000_usize;
    let tables = [
        support::table(
            "left_rows",
            &["file", "k", "n"],
            make_keyed_rows("l", "same_key", 1, n),
        ),
        support::table(
            "right_rows",
            &["file", "k", "n"],
            make_keyed_rows("r", "same_key", 2, n),
        ),
    ];

    let linear_queries = [
        (
            "forward semi-join",
            CompareClauseSpec::clause(
                vec![
                    CompareBindingSpec::bind("a", "left_rows"),
                    CompareBindingSpec::bind("b", "right_rows"),
                ],
                ComparePredSpec::eq(
                    CompareValueExpr::col("a", "k"),
                    CompareValueExpr::col("b", "k"),
                ),
                "a",
                "file",
            ),
        ),
        (
            "reversed semi-join",
            CompareClauseSpec::clause(
                vec![
                    CompareBindingSpec::bind("a", "left_rows"),
                    CompareBindingSpec::bind("b", "right_rows"),
                ],
                ComparePredSpec::eq(
                    CompareValueExpr::col("a", "k"),
                    CompareValueExpr::col("b", "k"),
                ),
                "b",
                "file",
            ),
        ),
        (
            "direct group-count",
            CompareClauseSpec::clause(
                vec![CompareBindingSpec::bind("a", "left_rows")],
                ComparePredSpec::count(
                    CompareBindingSpec::bind("b", "right_rows"),
                    CompareDistinctSpec::AllRows,
                    ComparePredSpec::eq(
                        CompareValueExpr::col("b", "k"),
                        CompareValueExpr::col("a", "k"),
                    ),
                    OrderComparison::Equal,
                    CompareValueExpr::int(1000),
                ),
                "a",
                "file",
            ),
        ),
        (
            "direct exists",
            CompareClauseSpec::clause(
                vec![CompareBindingSpec::bind("a", "left_rows")],
                ComparePredSpec::exists(
                    CompareBindingSpec::bind("b", "right_rows"),
                    ComparePredSpec::eq(
                        CompareValueExpr::col("b", "k"),
                        CompareValueExpr::col("a", "k"),
                    ),
                ),
                "a",
                "file",
            ),
        ),
    ];
    for (label, clause) in linear_queries {
        let prog = svc
            .compile(&[support::plan_compare(clause, &schemas)])
            .expect(label);
        let (hits, stats) = support::execute_program_with_stats(&prog, &tables).expect(label);
        assert_eq!(hits.len(), n, "{label}: expected {n} hits");
        assert_eq!(
            stats.key_probes, n,
            "{label}: expected exactly N O(1) key probes"
        );
        assert_eq!(
            stats.bucket_probes, 0_usize,
            "{label}: zero bucket cross-product probes"
        );
    }

    // 5. Tight per-key cross-product fanout cap rejects 120x120 repeated-key inner join (14,400 > 8,192).
    let prog_inner = svc
        .compile(&[support::plan_compare(lr_inner_clause(), &schemas)])
        .expect("compile inner join");
    assert_eq!(
        svc.execute(
            &prog_inner,
            &[
                support::table(
                    "left_rows",
                    &["file", "k", "n"],
                    make_keyed_rows("x", "dup", 1, 120),
                ),
                support::table(
                    "right_rows",
                    &["file", "k", "n"],
                    make_keyed_rows("y", "dup", 1, 120),
                ),
            ],
        ),
        Err(CompareExecError::JoinExplosion),
        "tight per-key fanout cap must reject 120x120 repeated-key inner join with JoinExplosion"
    );
}

/// Round 5: residual antijoin/semijoin and group-count (`AllRows` and `Distinct Column`) buckets
/// enforce the per-key fanout ceiling (`8,192`) even when total probes stay below the global cap (`65,536`).
#[test]
fn round5_residual_subquery_buckets_enforce_per_key_fanout_budget() {
    let schemas = lr_schemas();
    let svc = support::make_compare_service();

    // 120 x 120 = 14,400 probes: > 8,192 (per-key cap) and < 65,536 (global cap).
    let dup_left: Vec<CompareRow> = (0_usize..120_usize)
        .map(|idx| {
            support::row(vec![
                support::file_cell(&format!("l{idx:03}")),
                support::text("dup"),
                CompareCell::Number(1_i64),
            ])
        })
        .collect();
    let dup_right: Vec<CompareRow> = (0_usize..120_usize)
        .map(|idx| {
            support::row(vec![
                support::file_cell(&format!("r{idx:03}")),
                support::text("dup"),
                CompareCell::Number(5_i64),
            ])
        })
        .collect();
    let dup_tables = [
        support::table("left_rows", &["file", "k", "n"], dup_left),
        support::table("right_rows", &["file", "k", "n"], dup_right),
    ];

    // 1. Residual `exists(...)` bucket scan hits per-key `JoinExplosion`.
    let prog_exists = svc
        .compile(&[support::plan_compare(
            CompareClauseSpec::clause(
                vec![CompareBindingSpec::bind("a", "left_rows")],
                ComparePredSpec::exists(
                    CompareBindingSpec::bind("b", "right_rows"),
                    lr_residual_sub_pred(FactComparison::Less),
                ),
                "a",
                "file",
            ),
            &schemas,
        )])
        .expect("compile residual exists");
    assert_eq!(
        svc.execute(&prog_exists, &dup_tables),
        Err(CompareExecError::JoinExplosion),
        "120x120 residual exists bucket must hit per-key JoinExplosion"
    );

    // 2. Residual `not exists(...)` bucket scan hits per-key `JoinExplosion`.
    let prog_not_exists = svc
        .compile(&[support::plan_compare(
            CompareClauseSpec::clause(
                vec![CompareBindingSpec::bind("a", "left_rows")],
                ComparePredSpec::not_exists(
                    CompareBindingSpec::bind("b", "right_rows"),
                    lr_residual_sub_pred(FactComparison::Less),
                ),
                "a",
                "file",
            ),
            &schemas,
        )])
        .expect("compile residual not exists");
    assert_eq!(
        svc.execute(&prog_not_exists, &dup_tables),
        Err(CompareExecError::JoinExplosion),
        "120x120 residual not-exists bucket must hit per-key JoinExplosion"
    );

    // 3. Residual `count(...)` (`AllRows`) bucket scan hits per-key `JoinExplosion`.
    let prog_count_all = svc
        .compile(&[support::plan_compare(
            CompareClauseSpec::clause(
                vec![CompareBindingSpec::bind("a", "left_rows")],
                ComparePredSpec::count(
                    CompareBindingSpec::bind("b", "right_rows"),
                    CompareDistinctSpec::AllRows,
                    lr_residual_sub_pred(FactComparison::Greater),
                    OrderComparison::Equal,
                    CompareValueExpr::int(120),
                ),
                "a",
                "file",
            ),
            &schemas,
        )])
        .expect("compile residual count all");
    assert_eq!(
        svc.execute(&prog_count_all, &dup_tables),
        Err(CompareExecError::JoinExplosion),
        "120x120 residual AllRows group-count bucket must hit per-key JoinExplosion"
    );

    // 4. Residual `count(... distinct file ...)` (`Column`) bucket scan hits per-key `JoinExplosion`.
    let prog_count_distinct = svc
        .compile(&[support::plan_compare(
            CompareClauseSpec::clause(
                vec![CompareBindingSpec::bind("a", "left_rows")],
                ComparePredSpec::count(
                    CompareBindingSpec::bind("b", "right_rows"),
                    CompareDistinctSpec::DistinctColumn("file".into()),
                    lr_residual_sub_pred(FactComparison::Greater),
                    OrderComparison::Equal,
                    CompareValueExpr::int(120),
                ),
                "a",
                "file",
            ),
            &schemas,
        )])
        .expect("compile residual count distinct");
    assert_eq!(
        svc.execute(&prog_count_distinct, &dup_tables),
        Err(CompareExecError::JoinExplosion),
        "120x120 residual Distinct-Column group-count bucket must hit per-key JoinExplosion"
    );

    // 5. Control: 120 distinct keys (1 row per bucket) execute cleanly with zero false explosion.
    let uniq_left: Vec<CompareRow> = (0_usize..120_usize)
        .map(|idx| {
            support::row(vec![
                support::file_cell(&format!("ul{idx:03}")),
                support::text(&format!("k{idx:03}")),
                CompareCell::Number(1_i64),
            ])
        })
        .collect();
    let uniq_right: Vec<CompareRow> = (0_usize..120_usize)
        .map(|idx| {
            support::row(vec![
                support::file_cell(&format!("ur{idx:03}")),
                support::text(&format!("k{idx:03}")),
                CompareCell::Number(5_i64),
            ])
        })
        .collect();
    let uniq_tables = [
        support::table("left_rows", &["file", "k", "n"], uniq_left),
        support::table("right_rows", &["file", "k", "n"], uniq_right),
    ];
    let uniq_hits = svc
        .execute(&prog_count_distinct, &uniq_tables)
        .expect("distinct-key residual count must succeed")
        .0;
    assert_eq!(uniq_hits.len(), 0_usize);
}

/// Round 6: strictly linear 70,000-row 1-to-1 inner joins, filtered semi-joins, residual
/// anti-joins, and residual group-counts (`candidates.len() == 1`) must NOT charge multi-row
/// `bucket_probes` or abort with `JoinExplosion`.
#[test]
fn round6_linear_70k_one_to_one_joins_and_subqueries_succeed_without_join_explosion() {
    let schemas = lr_schemas();
    let svc = support::make_compare_service();
    let n = 70_000_usize;

    let left_rows: Vec<CompareRow> = (0_usize..n)
        .map(|idx| {
            support::row(vec![
                support::file_cell(&format!("l{idx:05}")),
                support::text(&format!("k{idx:05}")),
                CompareCell::Number(1_i64),
            ])
        })
        .collect();
    let right_rows: Vec<CompareRow> = (0_usize..n)
        .map(|idx| {
            support::row(vec![
                support::file_cell(&format!("r{idx:05}")),
                support::text(&format!("k{idx:05}")),
                CompareCell::Number(2_i64),
            ])
        })
        .collect();
    let tables = [
        support::table("left_rows", &["file", "k", "n"], left_rows),
        support::table("right_rows", &["file", "k", "n"], right_rows),
    ];

    // 1. 70k 1-to-1 inner join.
    let prog_inner = svc
        .compile(&[support::plan_compare(lr_inner_clause(), &schemas)])
        .expect("compile 70k inner join");
    let (hits_inner, stats_inner) = support::execute_program_with_stats(&prog_inner, &tables)
        .expect("70k 1-to-1 inner join succeeds");
    assert_eq!(hits_inner.len(), n);
    assert_eq!(stats_inner.bucket_probes, 0_usize);

    // 2. 70k 1-to-1 filtered semi-join.
    let prog_semi = svc
        .compile(&[support::plan_compare(lr_filtered_semi_clause(), &schemas)])
        .expect("compile 70k filtered semi-join");
    let (hits_semi, stats_semi) = support::execute_program_with_stats(&prog_semi, &tables)
        .expect("70k 1-to-1 filtered semi-join succeeds");
    assert_eq!(hits_semi.len(), n);
    assert_eq!(stats_semi.bucket_probes, 0_usize);

    // 3. 70k 1-to-1 residual anti-join (`not exists`).
    let prog_anti = svc
        .compile(&[support::plan_compare(
            CompareClauseSpec::clause(
                vec![CompareBindingSpec::bind("a", "left_rows")],
                ComparePredSpec::not_exists(
                    CompareBindingSpec::bind("b", "right_rows"),
                    lr_residual_sub_pred(FactComparison::Less),
                ),
                "a",
                "file",
            ),
            &schemas,
        )])
        .expect("compile 70k residual anti-join");
    let (hits_anti, stats_anti) = support::execute_program_with_stats(&prog_anti, &tables)
        .expect("70k 1-to-1 residual anti-join succeeds");
    assert_eq!(hits_anti.len(), n);
    assert_eq!(stats_anti.bucket_probes, 0_usize);

    // 4. 70k 1-to-1 residual count (`AllRows`).
    let prog_count = svc
        .compile(&[support::plan_compare(
            CompareClauseSpec::clause(
                vec![CompareBindingSpec::bind("a", "left_rows")],
                ComparePredSpec::count(
                    CompareBindingSpec::bind("b", "right_rows"),
                    CompareDistinctSpec::AllRows,
                    lr_residual_sub_pred(FactComparison::Greater),
                    OrderComparison::Equal,
                    CompareValueExpr::int(1),
                ),
                "a",
                "file",
            ),
            &schemas,
        )])
        .expect("compile 70k residual count");
    let (hits_count, stats_count) = support::execute_program_with_stats(&prog_count, &tables)
        .expect("70k 1-to-1 residual count succeeds");
    assert_eq!(hits_count.len(), n);
    assert_eq!(stats_count.bucket_probes, 0_usize);
}
