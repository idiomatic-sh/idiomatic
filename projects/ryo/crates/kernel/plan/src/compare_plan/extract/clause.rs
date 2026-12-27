//! Expansion and lowering of one `WrittenExtractClause` into Stage-1 `ExtractClause`s.

use super::super::errors::ComparePlanError;
use super::super::types::{CompareCellType, ExtractColumnPlan, ExtractExpr};
use super::column::{collect_column_bindings, lower_bound_extract_clause};
use super::{ExtractAccum, ExtractCtx};
use crate::pattern_plan::concepts::conditions::schema::{AssignedSlot, BoundScalar, ConditionEnv};
use crate::pattern_plan::schema::ScalarDomain;
use crate::pattern_plan::service::{RuleDefs, bind_clause_with_slots};
use crate::pattern_plan::types::{MatchProperty, MatchValue};
use ryo_ryoql::pattern::types::{
    CaptureName, WrittenClause, WrittenExtent, WrittenExtractClause, WrittenExtractColumn,
    WrittenValue,
};
use ryo_ryoql::query_tokens::types::WordText;
use std::collections::BTreeSet;

/// Lower one `WrittenExtractColumn` against the already-allocated capture slot table.
pub(super) fn lower_extract_column(
    col: &WrittenExtractColumn,
    env: &mut ConditionEnv<'_>,
) -> Result<ExtractColumnPlan, ComparePlanError> {
    if let WrittenValue::Property(alias, prop) = &col.value
        && prop.as_ref() == "span"
    {
        let slot = AssignedSlot::from((&mut *env.names, env.aliases, alias)).0;
        return Ok(ExtractColumnPlan {
            name: col.name.clone(),
            cell_type: CompareCellType::Span,
            expr: ExtractExpr::SlotSpan(slot),
        });
    }
    if let WrittenValue::Call(func, args) = &col.value
        && func.as_ref() == "span"
        && let [
            WrittenValue::Property(start_alias, first_prop),
            WrittenValue::Property(end_alias, second_prop),
        ] = args.as_slice()
        && first_prop.as_ref() == "span"
        && second_prop.as_ref() == "span"
    {
        let start_slot = AssignedSlot::from((&mut *env.names, env.aliases, start_alias)).0;
        let end_slot = AssignedSlot::from((&mut *env.names, env.aliases, end_alias)).0;
        return Ok(ExtractColumnPlan {
            name: col.name.clone(),
            cell_type: CompareCellType::Span,
            expr: ExtractExpr::HullSpan(start_slot, end_slot),
        });
    }
    let BoundScalar(val) = BoundScalar::try_from((&col.value, env))?;
    let cell_type = if matches!(val, MatchValue::Read(_, MatchProperty::File)) {
        CompareCellType::File
    } else {
        match ScalarDomain::from(&val) {
            ScalarDomain::Text => CompareCellType::Text,
            ScalarDomain::Number => CompareCellType::Number,
            ScalarDomain::Expression | ScalarDomain::Tuple(_) => {
                return Err(ComparePlanError::InvalidExtractColumn(col.name.clone()));
            }
        }
    };
    Ok(ExtractColumnPlan {
        name: col.name.clone(),
        cell_type,
        expr: ExtractExpr::Scalar(val),
    })
}

/// Synthetic root binding name used when an `extract` clause's root is anonymous and no column binds a slot.
const SYNTHETIC_ROOT: &str = "__extract_root";

/// Built-in relation name reserved for file metadata and forbidden as an `extract` target.
const RESERVED_FILES_RELATION: &str = "files";

/// Lower one `WrittenExtractClause` (potentially expanding disjunctive patterns into multiple `ExtractClause`s).
pub(super) fn lower_one_extract(
    ctx: ExtractCtx<'_>,
    written: &WrittenExtractClause,
    hosted_names: &BTreeSet<&str>,
    acc: &mut ExtractAccum,
) -> Result<(), ComparePlanError> {
    if written.relation.as_ref() == RESERVED_FILES_RELATION {
        return Err(ComparePlanError::ReservedRelation(written.relation.clone()));
    }
    if hosted_names.contains(written.relation.as_ref()) {
        return Err(ComparePlanError::DuplicateRelation(
            written.relation.clone(),
        ));
    }
    if written.columns.is_empty() {
        return Err(ComparePlanError::InvalidExtractColumn(
            written.relation.clone(),
        ));
    }
    let extra_slots = collect_column_bindings(&written.columns)?;

    let mut root = written.root.clone();
    let primary_emit = match &root.bind {
        CaptureName::Named(name) => name.clone(),
        CaptureName::Anonymous => {
            if let Some(first_slot) = extra_slots.first() {
                first_slot.clone()
            } else {
                let synth = WordText::from(SYNTHETIC_ROOT);
                root.bind = CaptureName::Named(synth.clone());
                synth
            }
        }
    };

    let synth_clause = WrittenClause {
        root,
        emit: primary_emit,
        extent: WrittenExtent::Single,
        conditions: written.conditions.clone(),
        or_groups: written.or_groups.clone(),
        suppression: written.suppression.clone(),
    };
    let defs = RuleDefs {
        patterns: ctx.program.patterns.as_slice(),
        steps: ctx.program.steps.as_slice(),
        consts: ctx.program.consts.as_slice(),
    };

    let bound_list = bind_clause_with_slots(
        defs,
        &synth_clause,
        &extra_slots,
        ctx.vocabulary,
        ctx.node_count,
        ctx.capabilities.multi_valued_fields,
    )?;
    for (matcher, names, aliases) in bound_list {
        lower_bound_extract_clause(ctx, written, matcher, names, &aliases, acc)?;
    }
    Ok(())
}
