//! Stage-1 `ExtractPlan` compilation coordinator validating relation headers and compiling match packs.

use super::super::errors::CompareCompileError;
use super::super::schema::{CompiledExtractSpec, ExtractProgram, ExtractRelationHeader};
use super::compile_extract_clause::compile_extract_clause;
use crate::direct_match::concepts::compiler;
use instrumentation::{Instruments, PointName};
use ryo_language::GrammarClosure;
use ryo_language::walk::concepts::syntax_tree_provider::interface::ProviderCapabilities;
use ryo_plan::compare_plan::types::ExtractPlan;
use ryo_table::table::types::Count;
use std::collections::BTreeMap;

/// Reserved built-in relation name that cannot be produced by Stage-1 extraction.
const RESERVED_FILES_RELATION: &str = "files";

/// Compile a Stage-1 `ExtractPlan` against `grammar` and `capabilities` into a screened `ExtractProgram`.
pub(super) fn compile_extract_plan_with_capabilities(
    grammar: &[GrammarClosure],
    capabilities: ProviderCapabilities,
    plan: &ExtractPlan,
    instruments: &impl Instruments,
) -> Result<ExtractProgram, CompareCompileError> {
    let mut relation_by_name: BTreeMap<&str, usize> = BTreeMap::new();
    let mut relations_vec = Vec::with_capacity(plan.schemas.len());
    for schema in &plan.schemas {
        if schema.name.as_ref() == RESERVED_FILES_RELATION {
            return Err(CompareCompileError::ReservedRelation);
        }
        let rel_idx = relations_vec.len();
        if relation_by_name
            .insert(schema.name.as_ref(), rel_idx)
            .is_some()
        {
            return Err(CompareCompileError::DuplicateRelation);
        }
        relations_vec.push(ExtractRelationHeader {
            name: Box::from(schema.name.as_ref()),
            columns: schema
                .columns
                .iter()
                .map(|col| Box::from(col.name.as_ref()))
                .collect(),
        });
    }
    let relations: Box<[ExtractRelationHeader]> = relations_vec.into_boxed_slice();

    let mut match_plans = Vec::with_capacity(plan.clauses.len());
    let mut specs = Vec::with_capacity(plan.clauses.len());
    let mut extra_exported: Vec<Box<[Count]>> = Vec::with_capacity(plan.clauses.len());
    for clause in &plan.clauses {
        if clause.relation.as_ref() == RESERVED_FILES_RELATION {
            return Err(CompareCompileError::ReservedRelation);
        }
        let Some(&relation_index) = relation_by_name.get(clause.relation.as_ref()) else {
            return Err(CompareCompileError::UnknownRelation);
        };
        let Some(header) = relations.get(relation_index) else {
            return Err(CompareCompileError::UnknownRelation);
        };
        if clause.columns.len() != header.columns.len() {
            return Err(CompareCompileError::UnknownRelation);
        }
        let compiled = compile_extract_clause(clause, capabilities)?;
        match_plans.push(compiled.match_plan);
        extra_exported.push(compiled.exported);
        specs.push(CompiledExtractSpec {
            relation_index,
            columns: compiled.columns,
        });
    }

    let direct = instruments.measure(PointName::from(module_path!()), || {
        compiler::service::pack::compile_pack_with_exports(
            grammar,
            capabilities,
            &match_plans,
            &extra_exported,
        )
    })?;
    Ok(ExtractProgram {
        direct,
        relations,
        specs: specs.into_boxed_slice(),
    })
}
