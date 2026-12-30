//! Whole-pack Stage-2 `ComparePlan` slice compilation into one `CompareProgram`.

use super::super::super::super::errors::CompareCompileError;
use super::super::super::super::schema::CompareProgram;
use super::super::types::RelationCatalog;
use super::CompareCompilerService;
use instrumentation::Instruments;
use ryo_plan::compare_plan::concepts::compare_lowerer::interface::CompareLowererServicePort;
use ryo_plan::compare_plan::types::ComparePlan;
use ryo_relations::table::types::Count;
use std::collections::BTreeMap;

impl<L: CompareLowererServicePort, I: Instruments> CompareCompilerService<L, I> {
    /// Compile a slice of planned Stage-2 `ComparePlan`s into one `CompareProgram`.
    pub(super) fn compile_program_inner(
        &self,
        plans: &[ComparePlan],
    ) -> Result<CompareProgram, CompareCompileError> {
        let total_clauses: usize = plans.iter().map(|plan| plan.clauses.len()).sum();
        let mut relations = RelationCatalog {
            names: Vec::new(),
            by_name: BTreeMap::new(),
        };
        let mut clauses = Vec::with_capacity(total_clauses);
        for (rule_idx, plan_clause) in plans
            .iter()
            .enumerate()
            .flat_map(|(idx, plan)| plan.clauses.iter().map(move |item| (idx, item)))
        {
            clauses.push(self.compile_clause(Count(rule_idx), plan_clause, &mut relations)?);
        }
        Ok(CompareProgram {
            relations: relations
                .names
                .into_iter()
                .map(|name| name.0)
                .collect::<Vec<Box<str>>>()
                .into_boxed_slice(),
            clauses: clauses.into_boxed_slice(),
        })
    }
}
