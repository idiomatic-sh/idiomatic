//! Shared column lookup, step indexing, and select expression resolution helpers.

use crate::expansion::service::shape;
use crate::expansion::types::Steps;
use crate::partition::concepts::columns::types::{
    Constantness, EqualityPair, Locality, ResolvedColumn, ShapeMatch, StepReach,
};
use crate::partition::types::{CrossingKey, KeyBytes};
use ryo_operators::compare::service::expression;
use ryo_operators::operator_catalog::service::items as select_items;
use ryo_operators::{
    Comparator, ExpressionColumn, PlanConstant, PlanExpression, RowCondition, SelectArguments,
    SelectedColumns, SourceAlias, StepNumber,
};
use ryo_table::{CellKind, ColumnNumber, Count, NameText, Shape, ShapeColumn};

/// Borrow the admitted columns of a [`Shape`].
pub(crate) fn shape_columns(step_shape: &Shape) -> &[ShapeColumn] {
    ryo_table::table::service::columns(step_shape)
}

/// Borrow one admitted column by [`ColumnNumber`].
pub(crate) fn shape_column(step_shape: &Shape, col: ColumnNumber) -> Option<&ShapeColumn> {
    let idx = usize::try_from(u32::from(col)).unwrap_or(usize::MAX);
    shape_columns(step_shape).get(idx)
}

/// Borrow the direct input steps of `step`.
pub(crate) fn step_inputs_of(steps: &Steps, step: StepNumber) -> &[StepNumber] {
    steps
        .as_ref()
        .inputs
        .get(usize::from(step))
        .map_or(&[], Vec::as_slice)
}

/// Read a step's locality classification without indexing panic.
pub(crate) fn locality_at(local: &[Locality], step: StepNumber) -> Locality {
    local
        .get(usize::from(step))
        .copied()
        .unwrap_or(Locality::Wide)
}

/// Read a step's reachability mark without indexing panic.
pub(crate) fn reach_at(reached: &[StepReach], step: StepNumber) -> StepReach {
    reached
        .get(usize::from(step))
        .copied()
        .unwrap_or(StepReach::Unreached)
}

/// Read a step's constantness mark without indexing panic.
pub(crate) fn constant_at(literal: &[Constantness], step: StepNumber) -> Constantness {
    literal
        .get(usize::from(step))
        .copied()
        .unwrap_or(Constantness::Varied)
}

/// Flatten top-level `And` conjuncts of a select condition.
pub(crate) fn flattened_condition(condition: &RowCondition) -> Vec<&PlanExpression> {
    let RowCondition::Tested(cond) = condition else {
        return Vec::new();
    };
    let mut terms = Vec::new();
    let mut stack = vec![expression(cond)];
    while let Some(node) = stack.pop() {
        if let PlanExpression::And(pair) = node {
            stack.push(&pair.right);
            stack.push(&pair.left);
        } else {
            terms.push(node);
        }
    }
    terms
}

/// Match a column-to-column equality comparison and resolve both sides.
pub(crate) fn equality_columns(
    steps: &Steps,
    select: &SelectArguments,
    term: &PlanExpression,
) -> Option<EqualityPair> {
    let PlanExpression::Compare(cmp) = term else {
        return None;
    };
    if cmp.comparator != Comparator::Equal {
        return None;
    }
    let (PlanExpression::Column(left), PlanExpression::Column(right)) =
        (cmp.left.as_ref(), cmp.right.as_ref())
    else {
        return None;
    };
    Some(EqualityPair {
        left: resolve_select_column(steps, select, left)?,
        right: resolve_select_column(steps, select, right)?,
    })
}

/// Match `col = "text"` or `"text" = col` for a symbol column on source slot `target`.
pub(crate) fn symbol_literal_equality(
    steps: &Steps,
    select: &SelectArguments,
    term: &PlanExpression,
    target: Count,
) -> Option<CrossingKey> {
    let PlanExpression::Compare(cmp) = term else {
        return None;
    };
    if cmp.comparator != Comparator::Equal {
        return None;
    }
    match (cmp.left.as_ref(), cmp.right.as_ref()) {
        (PlanExpression::Column(col_ref), PlanExpression::Literal(PlanConstant::Text(lit)))
        | (PlanExpression::Literal(PlanConstant::Text(lit)), PlanExpression::Column(col_ref)) => {
            let resolved = resolve_select_column(steps, select, col_ref)?;
            (resolved.source == target && resolved.kind == CellKind::Symbol).then(|| CrossingKey {
                column: resolved.column,
                text: KeyBytes::from(ryo_symbols::TextBytes::from(lit.as_ref().as_bytes())),
            })
        }
        _ => None,
    }
}

/// Resolve a select's `col` output column if it directly copies a source column.
pub(crate) fn select_output_column(
    steps: &Steps,
    select: &SelectArguments,
    col: ColumnNumber,
) -> Option<ResolvedColumn> {
    let col_idx = usize::try_from(u32::from(col)).unwrap_or(usize::MAX);
    match &select.columns {
        SelectedColumns::All => {
            let mut offset = col_idx;
            for (src_idx, source) in select.sources.iter().enumerate() {
                let src_cols = shape_columns(shape(steps, source.step));
                if let Some(col_item) = src_cols.get(offset) {
                    return Some(ResolvedColumn {
                        source: Count::from(src_idx),
                        column: ColumnNumber::from(u32::try_from(offset).unwrap_or(u32::MAX)),
                        kind: col_item.kind,
                    });
                }
                offset = offset.saturating_sub(src_cols.len());
            }
            None
        }
        SelectedColumns::Items(shared) => {
            let item = select_items(shared).get(col_idx)?;
            let PlanExpression::Column(col_ref) = &item.value else {
                return None;
            };
            resolve_select_column(steps, select, col_ref)
        }
    }
}

/// Resolve an [`ExpressionColumn`] against `select.sources` and their admitted shapes.
pub(crate) fn resolve_select_column(
    steps: &Steps,
    select: &SelectArguments,
    col_ref: &ExpressionColumn,
) -> Option<ResolvedColumn> {
    let col_name = NameText::from(col_ref.column.as_ref());
    match &col_ref.alias {
        SourceAlias::Written(alias) => {
            for (src_idx, source) in select.sources.iter().enumerate() {
                if let SourceAlias::Written(src_alias) = &source.alias
                    && src_alias == alias
                {
                    let src_shape = shape(steps, source.step);
                    let col = find_column_index(src_shape, col_name)?;
                    let col_item = shape_column(src_shape, col)?;
                    return Some(ResolvedColumn {
                        source: Count::from(src_idx),
                        column: col,
                        kind: col_item.kind,
                    });
                }
            }
            None
        }
        SourceAlias::Unwritten => {
            for (src_idx, source) in select.sources.iter().enumerate() {
                let src_shape = shape(steps, source.step);
                if let Some(col) = find_column_index(src_shape, col_name)
                    && let Some(col_item) = shape_column(src_shape, col)
                {
                    return Some(ResolvedColumn {
                        source: Count::from(src_idx),
                        column: col,
                        kind: col_item.kind,
                    });
                }
            }
            None
        }
    }
}

/// Report whether two shapes declare the exact same column names in order.
pub(crate) fn same_column_names(left: &Shape, right: &Shape) -> ShapeMatch {
    let left_cols = shape_columns(left);
    let right_cols = shape_columns(right);
    let identical = left_cols.len() == right_cols.len()
        && left_cols
            .iter()
            .zip(right_cols)
            .all(|(lhs, rhs)| lhs.name == rhs.name);
    if identical {
        ShapeMatch::Same
    } else {
        ShapeMatch::Different
    }
}

/// Find the column ordinal of `name` in `step_shape`.
pub(crate) fn find_column_index(step_shape: &Shape, name: NameText<'_>) -> Option<ColumnNumber> {
    shape_columns(step_shape)
        .iter()
        .position(|col| NameText::from(col.name.as_ref()) == name)
        .map(|idx| ColumnNumber::from(u32::try_from(idx).unwrap_or(u32::MAX)))
}

/// Find the cell kind of `name` in `step_shape`.
pub(crate) fn find_column_kind(step_shape: &Shape, name: NameText<'_>) -> Option<CellKind> {
    shape_columns(step_shape)
        .iter()
        .find(|col| NameText::from(col.name.as_ref()) == name)
        .map(|col| col.kind)
}
