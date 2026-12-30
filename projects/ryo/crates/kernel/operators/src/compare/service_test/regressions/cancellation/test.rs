//! Round-3 cancellation, overflow, and `Absent` semantics regression tests (R3-P0-07).

use super::super::super as support;
use super::super::super::super::errors::CompareCompileError;
use super::super::super::super::interface::CompareServicePort as _;
use super::super::super::super::schema::{CompareCell, RelationSet};
use instrumentation::Off;
use ryo_language::Count;
use ryo_plan::compare_plan::errors::ComparePlanError;
use ryo_plan::compare_plan::factory as plan_factory;
use ryo_plan::compare_plan::interface::ComparePlanServicePort as _;
use ryo_plan::compare_plan::types::{
    CompareBindingPlan, CompareCellType, CompareClause, CompareColumnRef, CompareComparison,
    CompareEmitAnchor, CompareExpr, ComparePlan, ComparePredicate, ParameterBindings,
};
use ryo_plan::pattern_plan::types::Comparison;
use ryo_ryoql::pattern::types::PatternLibrary;
use ryo_ryoql::query_tokens::types::WordText;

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
    let tokens = ryo_ryoql::query_tokens::factory::new(Off);
    let parser = ryo_ryoql::factory::new(tokens, PatternLibrary::empty(), Off);
    let planner = plan_factory::new(
        parser,
        ryo_plan::compare_plan::concepts::compare_lowerer::factory::new(
            ryo_plan::pattern_lower::factory::new(
                ryo_plan::pattern_plan::concepts::pattern_lowerer::factory::new(Off),
                Off,
            ),
            Off,
        ),
        Off,
    );
    let vocab = support::sample_vocab();
    let svc = support::make_compare_service();
    let empty = ParameterBindings::empty();

    for query in [
        "compare a in rel_a, b in rel_b where a.val = b.val + a.val - a.val; emit a.file;",
        "compare a in rel_a, b in rel_b where a.val - a.val = b.val - b.val; emit a.file;",
    ] {
        assert_eq!(
            planner.plan_query_with_capabilities(
                query.into(),
                &vocab,
                Count(4_usize),
                &schemas,
                &empty,
                support::test_caps(),
            ),
            Err(ComparePlanError::UnboundedJoin),
            "planner rejects R3-P0-07 key: {query}"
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
            fields: Vec::new(),
        }],
    };
    assert_eq!(
        svc.compile(&[bad_foreign_plan]).unwrap_err(),
        CompareCompileError::UnboundedJoin,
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
                    CompareCell::Number(10_i64),
                ]),
                support::row(vec![
                    support::file_cell("overflow"),
                    support::text("k2"),
                    CompareCell::Number(i64::MAX),
                ]),
                support::row(vec![
                    support::file_cell("absent"),
                    support::text("k3"),
                    CompareCell::Absent,
                ]),
                support::row(vec![
                    support::file_cell("zero"),
                    support::text("k4"),
                    CompareCell::Number(0_i64),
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
                    CompareCell::Number(10_i64),
                ]),
                support::row(vec![
                    support::file_cell("overflow_b"),
                    support::text("k2"),
                    CompareCell::Number(i64::MAX),
                ]),
                support::row(vec![
                    support::file_cell("absent_b"),
                    support::text("k3"),
                    CompareCell::Number(5_i64),
                ]),
                support::row(vec![
                    support::file_cell("zero_b"),
                    support::text("k4"),
                    CompareCell::Number(0_i64),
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
    let empty = ParameterBindings::empty();
    let q_residual = "
        compare a in rel_a, b in rel_b
        where a.key = b.key and a.val = b.val + a.val - a.val;
        emit a.file;
    ";
    let prog = svc
        .compile(&[support::plan_compare(q_residual, &schemas, &empty)])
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

    let q_shift = "compare a in rel_a, b in rel_b where a.val + 1 = b.val + 1; emit a.file;";
    let prog_shift = svc
        .compile(&[support::plan_compare(q_shift, &schemas, &empty)])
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
