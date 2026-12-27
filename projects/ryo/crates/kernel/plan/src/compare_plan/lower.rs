//! Lower Stage-2 `compare ... where ...; emit ...;` clauses against extracted and hosted relation schemas.

mod clause;
mod env;
mod expr;
mod pred;

use self::clause::lower_compare_clause;
use super::errors::ComparePlanError;
use super::types::{ComparePlan, RelationSchema};
use ryo_ryoql::pattern::types::{ConstDefinition, WrittenCompareClause};
use std::collections::BTreeMap;
use std::ops::ControlFlow;

/// Lower all Stage-2 `compare` clauses against the combined hosted and extracted relation schemas.
pub(super) fn lower_compare_plan(
    clauses: &[WrittenCompareClause],
    consts: &[ConstDefinition],
    hosted_schemas: &[RelationSchema],
    extracted_schemas: &[RelationSchema],
) -> Result<ComparePlan, ComparePlanError> {
    if clauses.is_empty() {
        return Ok(ComparePlan::empty());
    }
    let mut schemas: BTreeMap<&str, &RelationSchema> = BTreeMap::new();
    let mut dup_rel = ControlFlow::Continue(());
    for schema in hosted_schemas.iter().chain(extracted_schemas.iter()) {
        if schemas.insert(schema.name.as_ref(), schema).is_some() {
            dup_rel = ControlFlow::Break(&schema.name);
            break;
        }
    }
    if let ControlFlow::Break(name) = dup_rel {
        return Err(ComparePlanError::DuplicateRelation(name.clone()));
    }
    let mut lowered_clauses = Vec::with_capacity(clauses.len());
    for written in clauses {
        lowered_clauses.push(lower_compare_clause(written, &schemas, consts)?);
    }
    Ok(ComparePlan {
        clauses: lowered_clauses,
    })
}
