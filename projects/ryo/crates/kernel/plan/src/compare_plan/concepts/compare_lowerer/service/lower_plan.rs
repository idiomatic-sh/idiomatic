//! Whole-query Stage-2 `compare` plan lowering against hosted and extracted schemas.

use super::super::super::super::errors::ComparePlanError;
use super::super::super::super::types::{ComparePlan, RelationSchema};
use super::super::schema::PlanTextSlice;
use super::lower_clause;
use ryo_ryoql::pattern::types::{ConstDefinition, WrittenCompareClause};
use std::collections::BTreeMap;
use std::ops::ControlFlow;

/// Lower all owned Stage-2 `compare` clauses against hosted and extracted relation schemas.
pub(super) fn lower_compare_plan(
    clauses: Vec<WrittenCompareClause>,
    consts: &[ConstDefinition],
    hosted_schemas: &[RelationSchema],
    extracted_schemas: &[RelationSchema],
) -> Result<ComparePlan, ComparePlanError> {
    if clauses.is_empty() {
        return Ok(ComparePlan {
            clauses: Vec::new(),
        });
    }
    let mut schemas: BTreeMap<PlanTextSlice<'_>, &RelationSchema> = BTreeMap::new();
    let mut dup_rel = ControlFlow::Continue(());
    for schema in hosted_schemas.iter().chain(extracted_schemas.iter()) {
        if schemas
            .insert(PlanTextSlice(schema.name.as_ref()), schema)
            .is_some()
        {
            dup_rel = ControlFlow::Break(&schema.name);
            break;
        }
    }
    if let ControlFlow::Break(name) = dup_rel {
        return Err(ComparePlanError::DuplicateRelation(name.clone()));
    }
    let lowered_clauses = clauses
        .into_iter()
        .map(|written| lower_clause::lower_compare_clause(written, &schemas, consts))
        .collect::<Result<Vec<_>, ComparePlanError>>()?;
    Ok(ComparePlan {
        clauses: lowered_clauses,
    })
}
