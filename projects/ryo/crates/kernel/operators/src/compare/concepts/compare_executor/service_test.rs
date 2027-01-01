//! Contract and unit tests for `CompareExecutorServicePort`.

use super::super::super::schema::{EvalCell, EvalProgram, EvalRow, RelationSet};
use super::super::ir::schema::{
    CompiledCompareClause, CompiledCompareComparison, CompiledCompareExpr, CompiledCompareMatcher,
    CompiledComparePred, CompiledJoinKeyPair, CompiledJoinStep, JoinStepMode, RelationId,
    ScalarInt,
};
use super::constants::INITIAL_TUPLE_BATCH_CELL_CAP;
use super::factory;
use super::interface::CompareExecutorServicePort;
use super::service;
use super::types::{BoundRow, CursorPos, TupleBatch, TupleWidth};
use crate::direct_match::schema::RuleOrdinal;
use instrumentation::Off;
use ryo_plan::compare_plan::types::{
    CompareCellType, CompareColumnRef, CompareEmitAnchor, CompareEmitWitness,
};
use ryo_plan::pattern_plan::types::Comparison;
use ryo_relations::table::types::Count;
use std::sync::Arc;

fn check(service: &impl CompareExecutorServicePort) {
    let empty = EvalProgram {
        relations: Box::new([]),
        clauses: Box::new([]),
    };
    let hits = service
        .execute_program(&empty, &[])
        .expect("empty program executes");
    assert!(hits.0.is_empty());
}

#[test]
fn compare_executor_contract_smoke() {
    check(&factory::new(Off));
}

#[test]
fn single_clause_projects_seed_row_and_reports_zero_subquery_stats() {
    let prog = EvalProgram {
        relations: Box::new([Box::from("items")]),
        clauses: Box::new([CompiledCompareClause {
            rule: Count(2_usize),
            binding_count: Count(1_usize),
            seed_binding: Count(0_usize),
            seed_relation: RelationId(0_usize),
            seed_local_filters: Box::new([]),
            join_steps: Box::new([]),
            subqueries: Box::new([]),
            cycles: Box::new([]),
            top_subqueries: Box::new([]),
            top_cycles: Box::new([]),
            residual_predicates: Box::new([]),
            anchor: CompareEmitAnchor::FileColumn(CompareColumnRef {
                binding: Count(0_usize),
                column: Count(0_usize),
                cell_type: CompareCellType::File,
            }),
            witness: CompareEmitWitness::Absent,
            fields: Box::new([]),
        }]),
    };
    let table = RelationSet {
        name: Box::from("items"),
        columns: Box::new([Box::from("file")]),
        rows: vec![EvalRow {
            cells: Box::new([EvalCell::File(Box::from("alpha.txt"))]),
        }],
    };
    let svc = factory::new(Off);
    let hits = svc
        .execute_program(&prog, std::slice::from_ref(&table))
        .expect("executes");
    assert_eq!(hits.0.len(), 1_usize);
    assert_eq!(hits.0[0].rule, RuleOrdinal(2_usize));
    assert_eq!(hits.0[0].file.as_ref(), "alpha.txt");

    let stats_out = svc
        .execute_program_with_stats(&prog, &[table])
        .expect("stats");
    assert_eq!(stats_out.hits.len(), 1_usize);
    assert_eq!(stats_out.subquery_builds.0, 0_usize);
}

#[test]
fn wide_selective_seed_scan_caps_initial_tuple_batch_reservation() {
    let binding_count = 64_usize;
    let row_count = 10_000_usize;
    let rows: Vec<EvalRow> = (0_usize..row_count)
        .map(|idx| EvalRow {
            cells: Box::new([EvalCell::Number(i64::try_from(idx).expect("i64"))]),
        })
        .collect();
    let table = RelationSet {
        name: Box::from("wide_seed"),
        columns: Box::new([Box::from("n")]),
        rows,
    };
    let make_clause = |target: i64| CompiledCompareClause {
        rule: Count(0_usize),
        binding_count: Count(binding_count),
        seed_binding: Count(0_usize),
        seed_relation: RelationId(0_usize),
        seed_local_filters: Box::new([CompiledComparePred::Compare(Arc::new(
            CompiledCompareComparison {
                left: CompiledCompareExpr::Column(CompareColumnRef {
                    binding: Count(0_usize),
                    column: Count(0_usize),
                    cell_type: CompareCellType::Number,
                }),
                comparison: Comparison::Equal,
                matcher: CompiledCompareMatcher::Scalar(CompiledCompareExpr::Number(ScalarInt(
                    target,
                ))),
            },
        ))]),
        join_steps: Box::new([]),
        subqueries: Box::new([]),
        cycles: Box::new([]),
        top_subqueries: Box::new([]),
        top_cycles: Box::new([]),
        residual_predicates: Box::new([]),
        anchor: CompareEmitAnchor::FileColumn(CompareColumnRef {
            binding: Count(0_usize),
            column: Count(0_usize),
            cell_type: CompareCellType::Number,
        }),
        witness: CompareEmitWitness::Absent,
        fields: Box::new([]),
    };
    let prog = EvalProgram {
        relations: Box::new([Box::from("wide_seed")]),
        clauses: Box::new([]),
    };

    // 10,000 rows * 64 bindings = 640,000 raw cells, all rejected: initial capacity must stay capped.
    let reject_all = make_clause(-1_i64);
    let empty_batch =
        service::scan_seed_rows_for_test(&prog, &reject_all, std::slice::from_ref(&table))
            .expect("reject-all seed scan");
    assert!(empty_batch.cells.is_empty());
    assert!(
        empty_batch.cells.capacity() <= INITIAL_TUPLE_BATCH_CELL_CAP,
        "wide rejected seed batch over-reserved {} cells (cap {})",
        empty_batch.cells.capacity(),
        INITIAL_TUPLE_BATCH_CELL_CAP
    );

    // Highly selective seed predicate (1 surviving row out of 10,000 wide rows).
    let match_one = make_clause(4_242_i64);
    let one_batch =
        service::scan_seed_rows_for_test(&prog, &match_one, std::slice::from_ref(&table))
            .expect("selective seed scan");
    assert_eq!(one_batch.cells.len(), binding_count);
    assert!(one_batch.cells.capacity() <= INITIAL_TUPLE_BATCH_CELL_CAP);
}

#[test]
fn dense_one_to_one_inner_join_and_filtered_semi_join_reuse_batch_in_place() {
    let row_count = 4_096_usize;
    let width = 16_usize;
    let left_rows: Vec<EvalRow> = (0_usize..row_count)
        .map(|idx| EvalRow {
            cells: Box::new([EvalCell::Number(i64::try_from(idx).expect("i64"))]),
        })
        .collect();
    let right_rows: Vec<EvalRow> = (0_usize..row_count)
        .map(|idx| EvalRow {
            cells: Box::new([
                EvalCell::Number(i64::try_from(idx).expect("i64")),
                EvalCell::Number(i64::try_from(idx * 2_usize).expect("i64")),
            ]),
        })
        .collect();
    let tables = [
        RelationSet {
            name: Box::from("left"),
            columns: Box::new([Box::from("k")]),
            rows: left_rows,
        },
        RelationSet {
            name: Box::from("right"),
            columns: Box::new([Box::from("k"), Box::from("v")]),
            rows: right_rows,
        },
    ];
    let prog = EvalProgram {
        relations: Box::new([Box::from("left"), Box::from("right")]),
        clauses: Box::new([]),
    };
    let mut cells = vec![BoundRow::Empty; row_count * width];
    for (idx, row) in tables[0].rows.iter().enumerate() {
        cells[idx * width] = BoundRow::Row(row);
    }
    let initial_ptr = cells.as_ptr();
    let batch = TupleBatch {
        width: TupleWidth(width),
        cells,
    };
    let inner_step = CompiledJoinStep {
        right_binding: Count(1_usize),
        right_relation: RelationId(1_usize),
        mode: JoinStepMode::InnerJoin,
        right_local_filters: Vec::new(),
        key_pairs: vec![CompiledJoinKeyPair {
            probe_expr: CompiledCompareExpr::Column(CompareColumnRef {
                binding: Count(0_usize),
                column: Count(0_usize),
                cell_type: CompareCellType::Number,
            }),
            build_expr: CompiledCompareExpr::Column(CompareColumnRef {
                binding: Count(1_usize),
                column: Count(0_usize),
                cell_type: CompareCellType::Number,
            }),
        }],
        post_step_filters: Vec::new(),
        clear_after: Vec::new(),
    };
    let joined = service::execute_join_step_for_test(&prog, &inner_step, batch, &tables)
        .expect("dense 1-to-1 inner join succeeds");
    assert_eq!(joined.cells.len(), row_count * width);
    assert_eq!(
        joined.cells.as_ptr(),
        initial_ptr,
        "dense 1-to-1 inner join must update TupleBatch in place without double-buffering"
    );
    assert!(matches!(joined.cells[1], BoundRow::Row(_)));

    // Filtered semi-join also reuses the same buffer in place while filtering half the rows.
    let semi_step = CompiledJoinStep {
        right_binding: Count(2_usize),
        right_relation: RelationId(1_usize),
        mode: JoinStepMode::SemiJoin,
        right_local_filters: Vec::new(),
        key_pairs: vec![CompiledJoinKeyPair {
            probe_expr: CompiledCompareExpr::Column(CompareColumnRef {
                binding: Count(0_usize),
                column: Count(0_usize),
                cell_type: CompareCellType::Number,
            }),
            build_expr: CompiledCompareExpr::Column(CompareColumnRef {
                binding: Count(2_usize),
                column: Count(0_usize),
                cell_type: CompareCellType::Number,
            }),
        }],
        post_step_filters: vec![CompiledComparePred::Compare(Arc::new(
            CompiledCompareComparison {
                left: CompiledCompareExpr::Column(CompareColumnRef {
                    binding: Count(2_usize),
                    column: Count(1_usize),
                    cell_type: CompareCellType::Number,
                }),
                comparison: Comparison::AtLeast,
                matcher: CompiledCompareMatcher::Scalar(CompiledCompareExpr::Number(ScalarInt(
                    i64::try_from(row_count).expect("i64"),
                ))),
            },
        ))],
        clear_after: Vec::new(),
    };
    let semi_out = service::execute_join_step_for_test(&prog, &semi_step, joined, &tables)
        .expect("filtered semi-join succeeds");
    assert_eq!(semi_out.cells.len(), (row_count / 2_usize) * width);
    assert_eq!(
        semi_out.cells.as_ptr(),
        initial_ptr,
        "filtered semi-join must compact TupleBatch in place without allocating a second batch"
    );
}

#[test]
fn clear_row_dead_slots_ignores_out_of_width_offsets() {
    let row = EvalRow {
        cells: Box::new([EvalCell::Number(7_i64)]),
    };
    let mut batch = TupleBatch {
        width: TupleWidth(2_usize),
        cells: vec![
            BoundRow::Row(&row),
            BoundRow::Row(&row),
            BoundRow::Row(&row),
            BoundRow::Row(&row),
        ],
    };
    service::clear_row_dead_slots_for_test(&mut batch, CursorPos(0_usize), &[Count(1), Count(2)]);
    assert!(matches!(batch.cells[0], BoundRow::Row(_)));
    assert!(matches!(batch.cells[1], BoundRow::Empty));
    assert!(
        matches!(batch.cells[2], BoundRow::Row(_)),
        "out-of-width dead slot offset must never clear the adjacent row"
    );
    assert!(matches!(batch.cells[3], BoundRow::Row(_)));
}

#[test]
fn clear_and_dedup_shrinks_excess_capacity_after_wide_row_collapse() {
    let row_count = 4_096_usize;
    let width = 16_usize;
    let left_rows: Vec<EvalRow> = (0_usize..row_count)
        .map(|idx| EvalRow {
            cells: Box::new([
                EvalCell::Number(i64::try_from(idx).expect("i64")),
                EvalCell::Number(1_i64),
            ]),
        })
        .collect();
    let right_rows = vec![EvalRow {
        cells: Box::new([EvalCell::Number(1_i64)]),
    }];
    let tables = [
        RelationSet {
            name: Box::from("left"),
            columns: Box::new([Box::from("id"), Box::from("k")]),
            rows: left_rows,
        },
        RelationSet {
            name: Box::from("right"),
            columns: Box::new([Box::from("k")]),
            rows: right_rows,
        },
    ];
    let prog = EvalProgram {
        relations: Box::new([Box::from("left"), Box::from("right")]),
        clauses: Box::new([]),
    };
    let mut cells = vec![BoundRow::Empty; row_count * width];
    for (idx, row) in tables[0].rows.iter().enumerate() {
        cells[idx * width] = BoundRow::Row(row);
    }
    let batch = TupleBatch {
        width: TupleWidth(width),
        cells,
    };
    let collapse_step = CompiledJoinStep {
        right_binding: Count(1_usize),
        right_relation: RelationId(1_usize),
        mode: JoinStepMode::InnerJoin,
        right_local_filters: Vec::new(),
        key_pairs: vec![CompiledJoinKeyPair {
            probe_expr: CompiledCompareExpr::Column(CompareColumnRef {
                binding: Count(0_usize),
                column: Count(1_usize),
                cell_type: CompareCellType::Number,
            }),
            build_expr: CompiledCompareExpr::Column(CompareColumnRef {
                binding: Count(1_usize),
                column: Count(0_usize),
                cell_type: CompareCellType::Number,
            }),
        }],
        post_step_filters: Vec::new(),
        clear_after: vec![Count(0_usize)],
    };
    let collapsed = service::execute_join_step_for_test(&prog, &collapse_step, batch, &tables)
        .expect("collapsing inner join succeeds");
    assert_eq!(collapsed.cells.len(), width);
    assert!(
        collapsed.cells.capacity() <= width * 4_usize,
        "clear_and_dedup must shrink excess capacity after 4096->1 collapse (got cap {})",
        collapsed.cells.capacity()
    );
}

#[test]
fn multi_row_bucket_join_handles_tuple_width_above_probe_retain_cap() {
    let width = 300_usize;
    let left_rows = vec![
        EvalRow {
            cells: Box::new([EvalCell::Number(1_i64), EvalCell::Number(7_i64)]),
        },
        EvalRow {
            cells: Box::new([EvalCell::Number(2_i64), EvalCell::Number(7_i64)]),
        },
    ];
    let right_rows = vec![
        EvalRow {
            cells: Box::new([EvalCell::Number(7_i64), EvalCell::Number(10_i64)]),
        },
        EvalRow {
            cells: Box::new([EvalCell::Number(7_i64), EvalCell::Number(20_i64)]),
        },
    ];
    let tables = [
        RelationSet {
            name: Box::from("left"),
            columns: Box::new([Box::from("id"), Box::from("k")]),
            rows: left_rows,
        },
        RelationSet {
            name: Box::from("right"),
            columns: Box::new([Box::from("k"), Box::from("v")]),
            rows: right_rows,
        },
    ];
    let prog = EvalProgram {
        relations: Box::new([Box::from("left"), Box::from("right")]),
        clauses: Box::new([]),
    };
    let mut cells = vec![BoundRow::Empty; 2_usize * width];
    cells[0] = BoundRow::Row(&tables[0].rows[0]);
    cells[width] = BoundRow::Row(&tables[0].rows[1]);
    let batch = TupleBatch {
        width: TupleWidth(width),
        cells,
    };
    let step = CompiledJoinStep {
        right_binding: Count(299_usize),
        right_relation: RelationId(1_usize),
        mode: JoinStepMode::InnerJoin,
        right_local_filters: Vec::new(),
        key_pairs: vec![CompiledJoinKeyPair {
            probe_expr: CompiledCompareExpr::Column(CompareColumnRef {
                binding: Count(0_usize),
                column: Count(1_usize),
                cell_type: CompareCellType::Number,
            }),
            build_expr: CompiledCompareExpr::Column(CompareColumnRef {
                binding: Count(299_usize),
                column: Count(0_usize),
                cell_type: CompareCellType::Number,
            }),
        }],
        post_step_filters: Vec::new(),
        clear_after: Vec::new(),
    };
    let out = service::execute_join_step_for_test(&prog, &step, batch, &tables)
        .expect("wide multi-row bucket join succeeds");
    assert_eq!(out.cells.len(), 4_usize * width);
    assert!(matches!(out.cells[299], BoundRow::Row(_)));
    assert!(matches!(out.cells[3_usize * width + 299], BoundRow::Row(_)));
}
