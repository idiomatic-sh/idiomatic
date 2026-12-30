//! Top-level Starlark decoders for `QueryClause`, `RuleArm`, `QuerySpec`, `ExtractClauseSpec`, and `MultiQuerySpec`.

use crate::constants;
use crate::decode::atoms::codec as atoms;
use crate::decode::compare as cmp;
use crate::decode::expr;
use crate::decode::shape;
use crate::decode::tests_spec as specs;
use crate::errors;
use crate::types::{OptionalValue, WireTag};
use ryo::query::{
    ColumnName, CompareClauseSpec, ExtractCellExpr, ExtractClauseSpec, ExtractColumnSpec,
    MatchQueryStage, MultiQuerySpec, QueryCaptureName, QueryClause, QueryRelationName, QuerySpec,
    RuleArm,
};
use ryo_bindings::BindingError;
use starlark::values::Value;

/// Decode one Stage-1 `QueryClause` dict.
pub(crate) fn decode_clause(val: Value<'_>) -> Result<QueryClause, BindingError> {
    let ctx = constants::CTX_CLAUSE;
    let dict = atoms::require_dict(val, ctx)?;
    atoms::expect_tag(&dict, constants::TAG_CLAUSE, ctx)?;
    let root = shape::decode_shape(atoms::field_value(&dict, constants::KEY_ROOT, ctx)?)?;
    let files = specs::decode_optional_file_filter(&dict)?;
    let conditions =
        expr::decode_fact_conditions(atoms::field_value(&dict, constants::KEY_WHERE, ctx)?)?;
    let or_groups =
        expr::decode_fact_disjunctions(atoms::field_value(&dict, constants::KEY_OR_GROUPS, ctx)?)?;
    Ok(QueryClause {
        root,
        files,
        conditions,
        or_groups,
    })
}

/// Decode one `RuleArm` dict (`emit`, `exclude`, `exclude_keyed`, or `exclude_span`).
pub(crate) fn decode_rule_arm(val: Value<'_>) -> Result<RuleArm, BindingError> {
    let ctx = constants::CTX_RULE_ARM;
    let dict = atoms::require_dict(val, ctx)?;
    let tag = atoms::require_tag(&dict, ctx)?;
    let clause = decode_clause(atoms::field_value(&dict, constants::KEY_CLAUSE, ctx)?)?;
    match WireTag(tag.0) {
        constants::TAG_ARM_EMIT => {
            let primary =
                QueryCaptureName::from(atoms::field_text(&dict, constants::KEY_PRIMARY, ctx)?.0);
            let extent =
                specs::decode_emit_extent(atoms::field_value(&dict, constants::KEY_EXTENT, ctx)?)?;
            let suppression = specs::decode_optional_suppression(&dict)?;
            Ok(RuleArm::Emit {
                clause,
                primary,
                extent,
                suppression,
            })
        }
        constants::TAG_ARM_EXCLUDE => {
            let target =
                QueryCaptureName::from(atoms::field_text(&dict, constants::KEY_TARGET, ctx)?.0);
            Ok(RuleArm::Exclude { clause, target })
        }
        constants::TAG_ARM_EXCLUDE_KEYED => {
            let target =
                QueryCaptureName::from(atoms::field_text(&dict, constants::KEY_TARGET, ctx)?.0);
            let key = QueryCaptureName::from(atoms::field_text(&dict, constants::KEY_KEY, ctx)?.0);
            Ok(RuleArm::ExcludeKeyed {
                clause,
                target,
                key,
            })
        }
        constants::TAG_ARM_EXCLUDE_SPAN => {
            let start =
                QueryCaptureName::from(atoms::field_text(&dict, constants::KEY_START, ctx)?.0);
            let end = QueryCaptureName::from(atoms::field_text(&dict, constants::KEY_END, ctx)?.0);
            Ok(RuleArm::ExcludeSpan { clause, start, end })
        }
        _ => Err(errors::unexpected_text(ctx, tag)),
    }
}

/// Decode a Stage-1 `QuerySpec` from a `query(...)` dict.
pub(crate) fn decode_query_spec(val: Value<'_>) -> Result<QuerySpec, BindingError> {
    let ctx = constants::CTX_QUERY;
    let dict = atoms::require_dict(val, ctx)?;
    atoms::expect_tag(&dict, constants::TAG_QUERY, ctx)?;
    let arms_list = atoms::require_list(atoms::field_value(&dict, constants::KEY_ARMS, ctx)?, ctx)?;
    let arms = arms_list
        .content()
        .iter()
        .map(|&item| decode_rule_arm(item))
        .collect::<Result<Vec<RuleArm>, BindingError>>()?;
    Ok(QuerySpec { arms })
}

/// Decode one Stage-1 `ExtractColumnSpec` dict (`col_scalar`, `col_span`, or `col_hull`).
pub(crate) fn decode_extract_column(val: Value<'_>) -> Result<ExtractColumnSpec, BindingError> {
    let ctx = constants::CTX_EXTRACT_COL;
    let dict = atoms::require_dict(val, ctx)?;
    let tag = atoms::require_tag(&dict, ctx)?;
    let name = ColumnName::from(atoms::field_text(&dict, constants::KEY_NAME, ctx)?.0);
    let cell = match WireTag(tag.0) {
        constants::TAG_COL_SCALAR => ExtractCellExpr::Scalar(expr::decode_fact_expr(
            atoms::field_value(&dict, constants::KEY_EXPR, ctx)?,
        )?),
        constants::TAG_COL_SPAN => ExtractCellExpr::SlotSpan(QueryCaptureName::from(
            atoms::field_text(&dict, constants::KEY_CAPTURE, ctx)?.0,
        )),
        constants::TAG_COL_HULL => ExtractCellExpr::HullSpan(
            QueryCaptureName::from(atoms::field_text(&dict, constants::KEY_START, ctx)?.0),
            QueryCaptureName::from(atoms::field_text(&dict, constants::KEY_END, ctx)?.0),
        ),
        _ => return Err(errors::unexpected_text(ctx, tag)),
    };
    Ok(ExtractColumnSpec { name, expr: cell })
}

/// Decode one Stage-1 `ExtractClauseSpec` dict.
pub(crate) fn decode_extract_clause(val: Value<'_>) -> Result<ExtractClauseSpec, BindingError> {
    let ctx = constants::CTX_EXTRACT;
    let dict = atoms::require_dict(val, ctx)?;
    atoms::expect_tag(&dict, constants::TAG_EXTRACT, ctx)?;
    let clause = decode_clause(atoms::field_value(&dict, constants::KEY_CLAUSE, ctx)?)?;
    let relation =
        QueryRelationName::from(atoms::field_text(&dict, constants::KEY_RELATION, ctx)?.0);
    let cols_list =
        atoms::require_list(atoms::field_value(&dict, constants::KEY_COLUMNS, ctx)?, ctx)?;
    let columns = cols_list
        .content()
        .iter()
        .map(|&item| decode_extract_column(item))
        .collect::<Result<Vec<ExtractColumnSpec>, BindingError>>()?;
    let suppression = specs::decode_optional_suppression(&dict)?;
    Ok(ExtractClauseSpec {
        clause,
        relation,
        columns,
        suppression,
    })
}

/// Decode a 2-stage `MultiQuerySpec` from a `multi_query(...)` dict.
pub(crate) fn decode_multi_query_spec(val: Value<'_>) -> Result<MultiQuerySpec, BindingError> {
    let ctx = constants::CTX_MULTI_QUERY;
    let dict = atoms::require_dict(val, ctx)?;
    atoms::expect_tag(&dict, constants::TAG_MULTI_QUERY, ctx)?;
    let match_query = match atoms::optional_field(&dict, constants::KEY_MATCH) {
        OptionalValue::Absent => MatchQueryStage::Absent,
        OptionalValue::Present(match_val) => {
            MatchQueryStage::Present(decode_query_spec(match_val)?)
        }
    };
    let extracts_list = atoms::require_list(
        atoms::field_value(&dict, constants::KEY_EXTRACTS, ctx)?,
        ctx,
    )?;
    let extracts = extracts_list
        .content()
        .iter()
        .map(|&item| decode_extract_clause(item))
        .collect::<Result<Vec<ExtractClauseSpec>, BindingError>>()?;
    let compares_list = atoms::require_list(
        atoms::field_value(&dict, constants::KEY_COMPARES, ctx)?,
        ctx,
    )?;
    let compares = compares_list
        .content()
        .iter()
        .map(|&item| cmp::decode_compare_clause(item))
        .collect::<Result<Vec<CompareClauseSpec>, BindingError>>()?;
    Ok(MultiQuerySpec {
        match_query,
        extracts,
        compares,
    })
}
