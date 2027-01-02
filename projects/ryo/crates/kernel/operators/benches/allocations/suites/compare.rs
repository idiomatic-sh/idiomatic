//! Heap allocation benchmark for Stage-2 `compare` execution.

use dhat::{HeapStats, Profiler};
use instrumentation::Off;
use ryo_operators::compare::concepts::{compare_compiler, compare_executor};
use ryo_operators::compare::factory as compare_factory;
use ryo_operators::compare::interface::CompareServicePort as _;
use ryo_operators::compare::schema::{EvalCell, EvalRow, RelationSet};
use ryo_operators::direct_match::concepts::compiler;
use ryo_plan::compare_plan::types::{
    CompareBindingPlan, CompareCellType, CompareClause, CompareColumnRef, CompareEmitAnchor,
    CompareEmitWitness, ComparePlan, ComparePredicate,
};
use ryo_relations::description::types::WordText;
use ryo_relations::table::types::Count;
use std::error::Error;
use std::hint;

/// Measure steady-state Stage-2 comparison execution and verify zero retained heap leaks.
fn measure_compare() -> Result<(), Box<dyn Error>> {
    let file_name = include_str!("../../../tests/fixtures/compare/join/input.txt").trim();
    let svc = compare_factory::new(
        compiler::factory::new(Off),
        compare_compiler::factory::new(
            ryo_plan::compare_plan::concepts::compare_lowerer::factory::new(Off),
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
            witness: CompareEmitWitness::Absent,
            fields: Vec::new(),
        }],
    };
    let program = svc.compile(&[plan])?;
    let relation = RelationSet {
        name: Box::from("items"),
        columns: Box::new([Box::from("file")]),
        rows: vec![EvalRow {
            cells: Box::new([EvalCell::File(Box::from(file_name))]),
        }],
    };

    let profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    {
        let hits = hint::black_box(
            svc.execute(hint::black_box(&program), std::slice::from_ref(&relation))?,
        );
        assert_eq!(hits.0.len(), 1, "expected 1 compare hit");
    }
    let after = HeapStats::get();
    drop(profiler);
    assert_eq!(
        after.curr_bytes, before.curr_bytes,
        "compare must retain zero live bytes"
    );
    ryo_replay::emit_allocation_sample(
        "compare/steady_state",
        after.max_bytes.saturating_sub(before.curr_bytes),
        after.total_blocks.saturating_sub(before.total_blocks),
        after.total_bytes.saturating_sub(before.total_bytes),
    );
    Ok(())
}

ryo_replay::allocation_cases! {
    fn steady_state_compare_fits_allocation_budget() {
        measure_compare();
    }
}
