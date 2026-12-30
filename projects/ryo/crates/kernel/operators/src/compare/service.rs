//! Profiled `CompareServicePort` implementation composing Stage-1 extraction and Stage-2 execution.

use super::concepts::compare_compiler::interface::CompareCompilerServicePort;
use super::concepts::compare_executor::interface::CompareExecutorServicePort;
use super::errors::{CompareCompileError, CompareExecError};
use super::interface::CompareServicePort;
use super::schema::{
    CompareHitList, CompareProgram, ExtractProgram, ExtractRelationHeader, ExtractedRow,
    RelationSet, RelationSetList,
};
use crate::direct_match::concepts::compiler::interface::CompilerServicePort;
use crate::direct_match::schema::DirectProgram;
use instrumentation::{Instruments, PointName};
use ryo_language::ProviderCapabilities;
use ryo_language::{Flag, GrammarClosure};
use ryo_plan::compare_plan::types::{ComparePlan, ExtractPlan};
use ryo_relations::table::types::Count;

impl ExtractProgram {
    /// Construct an empty extraction program backed by an empty `DirectProgram`.
    #[must_use = "use the constructed empty ExtractProgram rather than discarding it"]
    pub fn empty(direct: DirectProgram) -> Self {
        Self {
            direct,
            relations: Box::new([]),
            specs: Box::new([]),
        }
    }
}

/// Profiled Stage-2 comparison compiler and executor.
pub(super) struct CompareService<C, CC, CE, I> {
    /// Stage-1 direct-match pack compiler port.
    compiler: C,
    /// Stage-2 comparison and extraction plan compiler port.
    compare_compiler: CC,
    /// Stage-2 comparison executor port.
    compare_executor: CE,
    /// Exclusive measurement kit injected at construction.
    instruments: I,
}

impl<C, CC, CE, I> CompareService<C, CC, CE, I>
where
    C: CompilerServicePort,
    CC: CompareCompilerServicePort,
    CE: CompareExecutorServicePort,
    I: Instruments,
{
    /// Bind caller-selected compiler, compare-compiler, compare-executor, and instrumentation.
    pub(super) const fn new(
        compiler: C,
        compare_compiler: CC,
        compare_executor: CE,
        instruments: I,
    ) -> Self {
        Self {
            compiler,
            compare_compiler,
            compare_executor,
            instruments,
        }
    }
}

impl<C, CC, CE, I> CompareServicePort for CompareService<C, CC, CE, I>
where
    C: CompilerServicePort,
    CC: CompareCompilerServicePort,
    CE: CompareExecutorServicePort,
    I: Instruments,
{
    fn compile(&self, plans: &[ComparePlan]) -> Result<CompareProgram, CompareCompileError> {
        self.instruments
            .measure(PointName::from(module_path!()), || {
                self.compare_compiler.compile_program(plans)
            })
    }

    fn compile_extract_with_capabilities(
        &self,
        grammar: &[GrammarClosure],
        capabilities: ProviderCapabilities,
        plan: &ExtractPlan,
    ) -> Result<ExtractProgram, CompareCompileError> {
        self.instruments
            .measure(PointName::from(module_path!()), || {
                let prepared = self
                    .compare_compiler
                    .prepare_extract_pack(plan, capabilities)?;
                let direct = self.compiler.compile_with_exports(
                    grammar,
                    capabilities,
                    &prepared.match_plans,
                    &prepared.extra_exported,
                )?;
                Ok(ExtractProgram {
                    direct,
                    relations: prepared.relations,
                    specs: prepared.specs,
                })
            })
    }

    fn execute(
        &self,
        program: &CompareProgram,
        tables: &[RelationSet],
    ) -> Result<CompareHitList, CompareExecError> {
        self.instruments
            .measure(PointName::from(module_path!()), || {
                self.compare_executor.execute_program(program, tables)
            })
    }

    fn extract_is_empty(&self, program: &ExtractProgram) -> Flag {
        if program.specs.is_empty() {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    fn extract_relations<'a>(&self, program: &'a ExtractProgram) -> &'a [ExtractRelationHeader] {
        &program.relations
    }

    fn build_relation_sets(
        &self,
        program: &ExtractProgram,
        rows: &[ExtractedRow],
    ) -> Result<RelationSetList, CompareExecError> {
        self.instruments
            .measure(PointName::from(module_path!()), || {
                let mut counts = vec![0_usize; program.relations.len()];
                for extracted in rows {
                    let Some(count) = counts.get_mut(extracted.relation_index) else {
                        return Err(CompareExecError::InvalidRelationIndex);
                    };
                    *count += 1_usize;
                }
                let mut tables: Vec<RelationSet> = program
                    .relations
                    .iter()
                    .enumerate()
                    .map(|(idx, header)| {
                        let cap = match counts.get(idx) {
                            Some(&count) => count,
                            None => 0_usize,
                        };
                        RelationSet {
                            name: Box::from(header.name.as_ref()),
                            columns: header
                                .columns
                                .iter()
                                .map(|col| Box::from(col.as_ref()))
                                .collect(),
                            rows: Vec::with_capacity(cap),
                        }
                    })
                    .collect();
                for extracted in rows {
                    let Some(table) = tables.get_mut(extracted.relation_index) else {
                        return Err(CompareExecError::InvalidRelationIndex);
                    };
                    if extracted.row.cells.len() != table.columns.len() {
                        return Err(CompareExecError::ColumnOutOfBounds);
                    }
                    table
                        .rows
                        .extend_from_slice(std::slice::from_ref(&extracted.row));
                }
                Ok(RelationSetList(tables))
            })
    }

    fn clause_count(&self, program: &CompareProgram) -> Count {
        Count(program.clauses.len())
    }
}
