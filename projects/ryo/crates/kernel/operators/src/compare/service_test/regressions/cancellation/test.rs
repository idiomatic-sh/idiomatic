//! Round-3 cancellation, overflow, and `Absent` semantics regression tests (R3-P0-07).

use super::super::super as support;
use super::super::super::super::errors::PlanCompileError;
use super::super::super::super::interface::CompareServicePort as _;
use super::super::super::super::schema::{EvalCell, RelationSet};
use ryo_language::Count;
use ryo_plan::compare_plan::types::{
    CompareBindingPlan, CompareCellType, CompareClause, CompareColumnRef, CompareComparison,
    CompareEmitAnchor, CompareEmitWitness, CompareExpr, ComparePlan, ComparePredicate,
};
use ryo_plan::pattern_plan::types::Comparison;
use ryo_plan::query_builder::errors::QueryBuildError;
use ryo_plan::query_builder::schema::{
    CompareBindingSpec, CompareClauseSpec, ComparePredSpec, CompareValueExpr,
};
use ryo_relations::description::types::WordText;

/// R3-P0-07: foreign canceled bindings rejected at plan & compile time.
#[test]
fn round3_rejects_foreign_canceled_keys_at_plan_and_compile_time() {
    let schemas = [
        support::rel_schema(
            "rel_a",
            &[
                ("file", CompareCellType::File),
                ("key", CompareCellType::Text),
                ("val", CompareCellType::Number),
            ],
        ),
        support::rel_schema(
            "rel_b",
            &[
                ("file", CompareCellType::File),
                ("key", CompareCellType::Text),
                ("val", CompareCellType::Number),
            ],
        ),
    ];
    let svc = support::make_compare_service();
    let ab_bindings = || {
        vec![
            CompareBindingSpec::bind("a", "rel_a"),
            CompareBindingSpec::bind("b", "rel_b"),
        ]
    };

    for (label, clause) in [
        (
            "a.val = b.val + a.val - a.val",
            CompareClauseSpec::clause(
                ab_bindings(),
                ComparePredSpec::eq(
                    CompareValueExpr::col("a", "val"),
                    CompareValueExpr::Subtract(
                        Box::new(CompareValueExpr::Add(
                            Box::new(CompareValueExpr::col("b", "val")),
                            Box::new(CompareValueExpr::col("a", "val")),
                        )),
                        Box::new(CompareValueExpr::col("a", "val")),
                    ),
                ),
                "a",
                "file",
            ),
        ),
        (
            "a.val - a.val = b.val - b.val",
            CompareClauseSpec::clause(
                ab_bindings(),
                ComparePredSpec::eq(
                    CompareValueExpr::Subtract(
                        Box::new(CompareValueExpr::col("a", "val")),
                        Box::new(CompareValueExpr::col("a", "val")),
                    ),
                    CompareValueExpr::Subtract(
                        Box::new(CompareValueExpr::col("b", "val")),
                        Box::new(CompareValueExpr::col("b", "val")),
                    ),
                ),
                "a",
                "file",
            ),
        ),
    ] {
        assert_eq!(
            support::try_plan_compare(clause, &schemas),
            Err(QueryBuildError::UnboundedScanOrJoin),
            "planner rejects R3-P0-07 key: {label}"
        );
    }

    let a_val = CompareExpr::Column(CompareColumnRef {
        binding: Count(0_usize),
        column: Count(2_usize),
        cell_type: CompareCellType::Number,
    });
    let b_val = CompareExpr::Column(CompareColumnRef {
        binding: Count(1_usize),
        column: Count(2_usize),
        cell_type: CompareCellType::Number,
    });
    let bad_foreign_plan = ComparePlan {
        clauses: vec![CompareClause {
            bindings: vec![
                CompareBindingPlan {
                    alias: WordText::from("a"),
                    relation: WordText::from("rel_a"),
                },
                CompareBindingPlan {
                    alias: WordText::from("b"),
                    relation: WordText::from("rel_b"),
                },
            ],
            predicate: ComparePredicate::Compare(CompareComparison {
                left_expr: a_val.clone(),
                operator: Comparison::Equal,
                right_expr: CompareExpr::Subtract(
                    Box::new(CompareExpr::Add(Box::new(b_val), Box::new(a_val.clone()))),
                    Box::new(a_val),
                ),
            }),
            anchor: CompareEmitAnchor::FileColumn(CompareColumnRef {
                binding: Count(0_usize),
                column: Count(0_usize),
                cell_type: CompareCellType::File,
            }),
            witness: CompareEmitWitness::Absent,
            fields: Vec::new(),
        }],
    };
    assert_eq!(
        svc.compile(&[bad_foreign_plan]).unwrap_err(),
        PlanCompileError::UnboundedJoin,
        "physical compiler independently rejects a.val = b.val + a.val - a.val"
    );
}

fn round3_overflow_tables() -> [RelationSet; 2] {
    [
        support::table(
            "rel_a",
            &["file", "key", "val"],
            vec![
                support::row(vec![
                    support::file_cell("ok"),
                    support::text("k1"),
                    EvalCell::Number(10_i64),
                ]),
                support::row(vec![
                    support::file_cell("overflow"),
                    support::text("k2"),
                    EvalCell::Number(i64::MAX),
                ]),
                support::row(vec![
                    support::file_cell("absent"),
                    support::text("k3"),
                    EvalCell::Absent,
                ]),
                support::row(vec![
                    support::file_cell("zero"),
                    support::text("k4"),
                    EvalCell::Number(0_i64),
                ]),
            ],
        ),
        support::table(
            "rel_b",
            &["file", "key", "val"],
            vec![
                support::row(vec![
                    support::file_cell("ok_b"),
                    support::text("k1"),
                    EvalCell::Number(10_i64),
                ]),
                support::row(vec![
                    support::file_cell("overflow_b"),
                    support::text("k2"),
                    EvalCell::Number(i64::MAX),
                ]),
                support::row(vec![
                    support::file_cell("absent_b"),
                    support::text("k3"),
                    EvalCell::Number(5_i64),
                ]),
                support::row(vec![
                    support::file_cell("zero_b"),
                    support::text("k4"),
                    EvalCell::Number(0_i64),
                ]),
            ],
        ),
    ]
}

/// R3-P0-07: positive join + canceled residual preserves checked overflow and Absent semantics.
#[test]
fn round3_preserves_overflow_and_absent_semantics_for_canceled_expressions() {
    let schemas = [
        support::rel_schema(
            "rel_a",
            &[
                ("file", CompareCellType::File),
                ("key", CompareCellType::Text),
                ("val", CompareCellType::Number),
            ],
        ),
        support::rel_schema(
            "rel_b",
            &[
                ("file", CompareCellType::File),
                ("key", CompareCellType::Text),
                ("val", CompareCellType::Number),
            ],
        ),
    ];
    let svc = support::make_compare_service();
    let c_residual = CompareClauseSpec::clause(
        vec![
            CompareBindingSpec::bind("a", "rel_a"),
            CompareBindingSpec::bind("b", "rel_b"),
        ],
        ComparePredSpec::conjunction(
            ComparePredSpec::eq(
                CompareValueExpr::col("a", "key"),
                CompareValueExpr::col("b", "key"),
            ),
            ComparePredSpec::eq(
                CompareValueExpr::col("a", "val"),
                CompareValueExpr::Subtract(
                    Box::new(CompareValueExpr::Add(
                        Box::new(CompareValueExpr::col("b", "val")),
                        Box::new(CompareValueExpr::col("a", "val")),
                    )),
                    Box::new(CompareValueExpr::col("a", "val")),
                ),
            ),
        ),
        "a",
        "file",
    );
    let prog = svc
        .compile(&[support::plan_compare(c_residual, &schemas)])
        .expect("compile valid equi-key plus canceled residual");
    let tables = round3_overflow_tables();
    let hits = svc
        .execute(&prog, &tables)
        .expect("execute residual overflow/absent test")
        .0;
    let files: Vec<&str> = hits.iter().map(|hit| hit.file.as_ref()).collect();
    assert_eq!(
        files,
        vec!["ok", "zero"],
        "i64::MAX + i64::MAX overflow and Absent cells evaluate to false instead of rewriting"
    );

    let c_shift = CompareClauseSpec::clause(
        vec![
            CompareBindingSpec::bind("a", "rel_a"),
            CompareBindingSpec::bind("b", "rel_b"),
        ],
        ComparePredSpec::eq(
            CompareValueExpr::Add(
                Box::new(CompareValueExpr::col("a", "val")),
                Box::new(CompareValueExpr::int(1)),
            ),
            CompareValueExpr::Add(
                Box::new(CompareValueExpr::col("b", "val")),
                Box::new(CompareValueExpr::int(1)),
            ),
        ),
        "a",
        "file",
    );
    let prog_shift = svc
        .compile(&[support::plan_compare(c_shift, &schemas)])
        .expect("compile shifted equi-key");
    let shift_hits = svc
        .execute(&prog_shift, &tables)
        .expect("execute shifted equi-key")
        .0;
    let shift_files: Vec<&str> = shift_hits.iter().map(|hit| hit.file.as_ref()).collect();
    assert_eq!(
        shift_files,
        vec!["ok", "zero"],
        "i64::MAX + 1 overflows to Absent and never joins"
    );
}
