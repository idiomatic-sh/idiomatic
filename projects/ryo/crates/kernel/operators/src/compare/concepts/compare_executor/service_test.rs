//! Contract and unit tests for `CompareExecutorServicePort`.

use super::super::super::schema::{EvalCell, EvalProgram, EvalRow, RelationSet};
use super::super::ir::schema::{CompiledCompareClause, RelationId};
use super::factory;
use super::interface::CompareExecutorServicePort;
use crate::direct_match::schema::RuleOrdinal;
use instrumentation::Off;
use ryo_plan::compare_plan::types::{
    CompareCellType, CompareColumnRef, CompareEmitAnchor, CompareEmitWitness,
};
use ryo_relations::table::types::Count;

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
