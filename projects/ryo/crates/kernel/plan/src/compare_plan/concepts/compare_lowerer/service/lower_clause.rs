//! Single-clause Stage-2 `compare` lowering with binding, emit-field, and join validation.

use super::super::super::super::errors::ComparePlanError;
use super::super::super::super::types::{CompareBindingPlan, CompareClause, RelationSchema};
use super::super::schema::PlanTextSlice;
use super::super::types::{BoundCompareAlias, CompareEnv};
use super::{join_check, lower_expr, lower_leaf, lower_pred};
use ryo_ryoql::pattern::types::{ConstDefinition, WrittenCompareClause};
use ryo_ryoql::query_tokens::types::WordText;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::ControlFlow;

/// Lower and join-validate one owned Stage-2 `WrittenCompareClause`.
pub(super) fn lower_compare_clause<'a>(
    written: WrittenCompareClause,
    schemas: &'a BTreeMap<PlanTextSlice<'a>, &'a RelationSchema>,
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
    let mut seen_aliases: BTreeSet<WordText> = BTreeSet::new();
    let mut binding_plans = Vec::with_capacity(written.bindings.len());
    let mut dup_alias = ControlFlow::Continue(());
    for binding in written.bindings {
        if seen_aliases.contains(&binding.alias) {
            dup_alias = ControlFlow::Break(binding.alias);
            break;
        }
        let schema = lower_leaf::resolve_relation(&env, &binding.relation)?;
        seen_aliases.extend([WordText::from(binding.alias.as_ref())]);
        env.bindings.push(BoundCompareAlias {
            alias: WordText::from(binding.alias.as_ref()),
            schema,
        });
        binding_plans.push(CompareBindingPlan {
            alias: binding.alias,
            relation: binding.relation,
        });
    }
    if let ControlFlow::Break(alias) = dup_alias {
        return Err(ComparePlanError::DuplicateAlias(alias));
    }
    let predicate = lower_pred::lower_opt_predicate(written.predicate, &mut env)?;
    let anchor = lower_leaf::resolve_emit_anchor(&env, &written.emit_alias, &written.emit_column)?;
    let mut seen_fields: BTreeSet<WordText> = BTreeSet::new();
    let mut fields = Vec::with_capacity(written.emit_fields.len());
    let mut dup_field = ControlFlow::Continue(());
    for field in written.emit_fields {
        if seen_fields.contains(&field.name) {
            dup_field = ControlFlow::Break(field.name);
            break;
        }
        seen_fields.extend([WordText::from(field.name.as_ref())]);
        fields.push(lower_expr::lower_emit_field(field, &env)?);
    }
    if let ControlFlow::Break(name) = dup_field {
        return Err(ComparePlanError::DuplicateColumn(name));
    }
    let lowered = CompareClause {
        bindings: binding_plans,
        predicate,
        anchor,
        fields,
    };
    join_check::validate_compare_joins(&lowered)?;
    Ok(lowered)
}
