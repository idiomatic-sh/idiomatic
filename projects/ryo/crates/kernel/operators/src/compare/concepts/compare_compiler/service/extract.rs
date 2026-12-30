//! Stage-1 `ExtractPlan` header validation and pack assembly.

use super::super::super::super::errors::CompareCompileError;
use super::super::super::super::schema::{CompiledExtractSpec, ExtractRelationHeader};
use super::super::super::ir::schema::{RelationId, RelationLookup};
use super::super::constants::RESERVED_FILES_BYTES;
use super::super::types::PreparedExtractPack;
use super::extract_clause;
use ryo_language::ProviderCapabilities;
use ryo_plan::compare_plan::types::ExtractPlan;
use ryo_relations::table::types::Count;
use std::collections::BTreeMap;

/// Validate `plan` headers and compile every Stage-1 extraction clause into a `PreparedExtractPack`.
pub(super) fn prepare_extract_pack(
    plan: &ExtractPlan,
    capabilities: ProviderCapabilities,
) -> Result<PreparedExtractPack, CompareCompileError> {
    let mut relation_by_name: BTreeMap<RelationLookup<'_>, RelationId> = BTreeMap::new();
    let mut relations_vec = Vec::with_capacity(plan.schemas.len());
    for schema in &plan.schemas {
        if schema.name.as_ref().as_bytes() == RESERVED_FILES_BYTES {
            return Err(CompareCompileError::ReservedRelation);
        }
        let rel_id = RelationId(relations_vec.len());
        if relation_by_name
            .insert(RelationLookup(schema.name.as_ref()), rel_id)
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
        if clause.relation.as_ref().as_bytes() == RESERVED_FILES_BYTES {
            return Err(CompareCompileError::ReservedRelation);
        }
        let Some(&relation_id) = relation_by_name.get(&RelationLookup(clause.relation.as_ref()))
        else {
            return Err(CompareCompileError::UnknownRelation);
        };
        let Some(header) = relations.get(relation_id.0) else {
            return Err(CompareCompileError::UnknownRelation);
        };
        if clause.columns.len() != header.columns.len() {
            return Err(CompareCompileError::UnknownRelation);
        }
        let compiled = extract_clause::compile_extract_clause(clause, capabilities)?;
        match_plans.push(compiled.match_plan);
        extra_exported.push(compiled.exported);
        specs.push(CompiledExtractSpec {
            relation_index: relation_id.0,
            columns: compiled.columns,
        });
    }
    Ok(PreparedExtractPack {
        relations,
        match_plans,
        extra_exported,
        specs: specs.into_boxed_slice(),
    })
}
