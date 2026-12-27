//! Single-clause Stage-2 `compare` lowering with binding and emit-field validation.

use super::super::errors::ComparePlanError;
use super::super::service::join_check::validate_compare_clause_joins;
use super::super::types::{CompareClause, RelationSchema};
use super::env::CompareEnv;
use super::pred::lower_opt_predicate;
use ryo_ryoql::pattern::types::{ConstDefinition, WrittenCompareClause};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::ControlFlow;

/// Lower one Stage-2 `WrittenCompareClause` against `schemas` and `consts`.
pub(super) fn lower_compare_clause<'a>(
    written: &'a WrittenCompareClause,
    schemas: &'a BTreeMap<&'a str, &'a RelationSchema>,
    consts: &'a [ConstDefinition],
) -> Result<CompareClause, ComparePlanError> {
    if written.bindings.is_empty() {
        return Err(ComparePlanError::InvalidExpression);
    }
    let mut env = CompareEnv {
        schemas,
        consts,
        bindings: Vec::with_capacity(written.bindings.len()),
    };
    let mut seen_aliases = BTreeSet::new();
    let mut binding_plans = Vec::with_capacity(written.bindings.len());
    let mut dup_alias = ControlFlow::Continue(());
    for binding in &written.bindings {
        if !seen_aliases.insert(binding.alias.as_ref()) {
            dup_alias = ControlFlow::Break(&binding.alias);
            break;
        }
        binding_plans.push(env.bind_compare_relation(binding)?);
    }
    if let ControlFlow::Break(alias) = dup_alias {
        return Err(ComparePlanError::DuplicateAlias(alias.clone()));
    }
    let predicate = lower_opt_predicate(&written.predicate, &mut env)?;
    let anchor = env.resolve_emit_anchor(written)?;
    let mut seen_fields = BTreeSet::new();
    let mut fields = Vec::with_capacity(written.emit_fields.len());
    let mut dup_field = ControlFlow::Continue(());
    for field in &written.emit_fields {
        if !seen_fields.insert(field.name.as_ref()) {
            dup_field = ControlFlow::Break(&field.name);
            break;
        }
        fields.push(env.lower_emit_field(field)?);
    }
    if let ControlFlow::Break(name) = dup_field {
        return Err(ComparePlanError::DuplicateColumn(name.clone()));
    }
    let lowered = CompareClause {
        bindings: binding_plans,
        predicate,
        anchor,
        fields,
    };
    validate_compare_clause_joins(&lowered)?;
    Ok(lowered)
}
