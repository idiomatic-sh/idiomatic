//! Bounded heap allocation proof for Stage-2 `compare` execution.

use dhat::{HeapStats, Profiler};
use instrumentation::Off;
use ryo_operators::compare::concepts::{compare_compiler, compare_executor};
use ryo_operators::compare::factory as compare_factory;
use ryo_operators::compare::interface::CompareServicePort as _;
use ryo_operators::compare::schema::{CompareCell, CompareRow, RelationSet};
use ryo_operators::direct_match::concepts::compiler;
use ryo_plan::compare_plan::types::{
    CompareBindingPlan, CompareCellType, CompareClause, CompareColumnRef, CompareEmitAnchor,
    ComparePlan, ComparePredicate,
};
use ryo_relations::table::types::Count;
use ryo_ryoql::query_tokens::types::WordText;
use std::hint;

/// Measure steady-state Stage-2 comparison execution within a tight allocation budget.
fn measure_compare() {
    let file_name = include_str!("../../fixtures/compare/join/input.txt").trim();
    let svc = compare_factory::new(
        compiler::factory::new(Off),
        compare_compiler::factory::new(
            ryo_plan::compare_plan::concepts::compare_lowerer::factory::new(
                ryo_plan::pattern_lower::factory::new(
                    ryo_plan::pattern_plan::concepts::pattern_lowerer::factory::new(Off),
                    Off,
                ),
                Off,
            ),
            Off,
        ),
        compare_executor::factory::new(Off),
        Off,
    );
    let plan = ComparePlan {
        clauses: vec![CompareClause {
            bindings: vec![CompareBindingPlan {
                alias: WordText::from("r0"),
                relation: WordText::from("items"),
            }],
            predicate: ComparePredicate::True,
            anchor: CompareEmitAnchor::FileColumn(CompareColumnRef {
                binding: Count(0),
                column: Count(0),
                cell_type: CompareCellType::File,
            }),
            fields: Vec::new(),
        }],
    };
    let program = svc.compile(&[plan]).expect("compare plan compiles");
    let relation = RelationSet {
        name: Box::from("items"),
        columns: Box::new([Box::from("file")]),
        rows: vec![CompareRow {
            cells: Box::new([CompareCell::File(Box::from(file_name))]),
        }],
    };

    let profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    {
        let hits = hint::black_box(
            svc.execute(hint::black_box(&program), std::slice::from_ref(&relation))
                .expect("compare executes"),
        );
        assert_eq!(hits.0.len(), 1);
    }
    let after = HeapStats::get();
    drop(profiler);
    assert_eq!(after.curr_bytes, before.curr_bytes);
    assert!(
        after.total_blocks - before.total_blocks <= 32,
        "compare allocation budget exceeded: {} blocks",
        after.total_blocks - before.total_blocks
    );
}

ryo_replay::allocation_cases! {
    fn steady_state_compare_fits_allocation_budget() {
        measure_compare();
    }
}
