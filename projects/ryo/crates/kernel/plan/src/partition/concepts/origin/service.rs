//! Backward node-origin tracing and native child-extent recognition for crossing bounds.

use crate::expansion::service::{bases, calls, shape};
use crate::expansion::types::Steps;
use crate::partition::concepts::columns::service::{
    equality_columns, find_column_index, flattened_condition, locality_at, same_column_names,
    select_output_column, shape_column, shape_columns, symbol_literal_equality,
};
use crate::partition::concepts::columns::types::{EqualityPair, Locality, ShapeMatch};
use crate::partition::concepts::origin::types::{AxisOrientation, OriginDepth};
use crate::partition::constants::{CHILD_COLUMN, ID_COLUMN, PARENT_COLUMN};
use crate::partition::types::{BaseUse, NodeDemand};
use ryo_operators::{AxisArguments, Direction, OperatorCall, SelectArguments, StepNumber};
use ryo_relations::{FactForm, NodeExtent};
use ryo_table::{CellKind, ColumnNumber, NameText};

/// Maximum recursion depth when tracing a node column's file-local origin.
pub(crate) const ORIGIN_DEPTH: OriginDepth = OriginDepth(32);

/// Decrement recursion budget, returning `None` once exhausted.
const fn step_depth(depth: OriginDepth) -> Option<OriginDepth> {
    match depth.0.checked_sub(1) {
        Some(next) => Some(OriginDepth(next)),
        None => None,
    }
}

/// Return the native child extent when `source` is a catalog node-table `(parent, child)` base.
pub(crate) fn native_child_extent(steps: &Steps, source: StepNumber) -> Option<NodeExtent> {
    if !matches!(
        calls(steps).get(usize::from(source)),
        Some(OperatorCall::Base(_))
    ) {
        return None;
    }
    let step_shape = shape(steps, source);
    let [first_col, second_col] = shape_columns(step_shape) else {
        return None;
    };
    let is_parent_child = NameText::from(first_col.name.as_ref()) == PARENT_COLUMN
        && first_col.kind == CellKind::Node
        && NameText::from(second_col.name.as_ref()) == CHILD_COLUMN
        && second_col.kind == CellKind::Node;
    if !is_parent_child {
        return None;
    }
    bases(steps, source).iter().find_map(|base| match base {
        BaseUse::Catalog {
            form: FactForm::NodeTable(extent),
            ..
        } => Some(*extent),
        BaseUse::Catalog {
            form: FactForm::Filled { .. },
            ..
        }
        | BaseUse::Hosted { .. }
        | BaseUse::Declared(_)
        | BaseUse::Observation(_) => None,
    })
}

/// Map an axis direction to its hierarchical orientation when ancestor or descendant.
pub(crate) const fn axis_orientation(direction: Direction) -> Option<AxisOrientation> {
    match direction {
        Direction::Ancestor | Direction::NearestAncestor | Direction::Parent => {
            Some(AxisOrientation::Ancestor)
        }
        Direction::Descendant | Direction::Child => Some(AxisOrientation::Descendant),
        Direction::Deep | Direction::PreviousSibling | Direction::NextSibling => None,
    }
}

/// Deduplicate and normalize a union of [`NodeDemand`] parts.
pub(crate) fn union_demands(parts: Vec<NodeDemand>) -> NodeDemand {
    let mut seen = Vec::new();
    for part in parts {
        match part {
            NodeDemand::Union(inner) => {
                for each in inner {
                    if !seen.contains(&each) {
                        seen.push(each);
                    }
                }
            }
            other @ (NodeDemand::Column { .. }
            | NodeDemand::Children(..)
            | NodeDemand::Below(..)
            | NodeDemand::Above(..)) => {
                if !seen.contains(&other) {
                    seen.push(other);
                }
            }
        }
    }
    if seen.len() == 1 {
        seen.remove(0)
    } else {
        NodeDemand::Union(seen)
    }
}

/// Trace a superset of the node values `step`'s `col` can hold back to file-local steps.
pub(crate) fn node_origin(
    steps: &Steps,
    local: &[Locality],
    step: StepNumber,
    col: ColumnNumber,
    depth: OriginDepth,
) -> Option<NodeDemand> {
    let next_depth = step_depth(depth)?;
    if shape_column(shape(steps, step), col).map(|col_item| col_item.kind) != Some(CellKind::Node) {
        return None;
    }
    if locality_at(local, step) == Locality::Local {
        return Some(NodeDemand::Column {
            step,
            column: col,
            keys: Vec::new(),
        });
    }
    let call = calls(steps).get(usize::from(step))?;
    if let OperatorCall::Select(select) = call {
        select_node_origin(steps, local, select, col, next_depth)
    } else if let OperatorCall::Union(args) = call {
        let left_shape = shape(steps, args.left);
        let mut demands = Vec::with_capacity(2 + args.extra.len());
        for src in std::iter::once(args.left)
            .chain(std::iter::once(args.right))
            .chain(args.extra.iter().copied())
        {
            if src != args.left
                && same_column_names(left_shape, shape(steps, src)) != ShapeMatch::Same
            {
                return None;
            }
            demands.push(node_origin(steps, local, src, col, next_depth)?);
        }
        Some(union_demands(demands))
    } else if let OperatorCall::Antijoin(anti) = call {
        node_origin(steps, local, anti.left, col, next_depth)
    } else if let OperatorCall::Project(project) = call {
        let col_idx = usize::try_from(u32::from(col)).unwrap_or(usize::MAX);
        let name = project.columns.get(col_idx)?;
        let at = find_column_index(shape(steps, project.from), NameText::from(name.as_ref()))?;
        node_origin(steps, local, project.from, at, next_depth)
    } else if let OperatorCall::Extend(extend) = call {
        let col_idx = usize::try_from(u32::from(col)).unwrap_or(usize::MAX);
        if col_idx >= shape_columns(shape(steps, extend.from)).len() {
            return None;
        }
        node_origin(steps, local, extend.from, col, next_depth)
    } else if let OperatorCall::Axis(axis) = call {
        axis_node_origin(steps, local, axis, col, next_depth)
    } else {
        None
    }
}

/// Trace a `select` output node column to its file-local origin.
fn select_node_origin(
    steps: &Steps,
    local: &[Locality],
    select: &SelectArguments,
    col: ColumnNumber,
    next_depth: OriginDepth,
) -> Option<NodeDemand> {
    let resolved = select_output_column(steps, select, col)?;
    if resolved.kind != CellKind::Node {
        return None;
    }
    let src_step = select.sources.get(usize::from(resolved.source))?.step;
    if locality_at(local, src_step) != Locality::Local {
        return node_origin(steps, local, src_step, resolved.column, next_depth);
    }
    let terms = flattened_condition(&select.condition);
    if let Some(extent) = native_child_extent(steps, src_step) {
        return child_join_origin(steps, local, select, resolved, &terms, extent, next_depth);
    }
    let mut keys = Vec::new();
    for term in &terms {
        if let Some(key) = symbol_literal_equality(steps, select, term, resolved.source) {
            keys.push(key);
        }
    }
    Some(NodeDemand::Column {
        step: src_step,
        column: resolved.column,
        keys,
    })
}

/// Trace a child-column join over a native `(parent, child)` edge table back to its parent driver.
fn child_join_origin(
    steps: &Steps,
    local: &[Locality],
    select: &SelectArguments,
    resolved: crate::partition::concepts::columns::types::ResolvedColumn,
    terms: &[&ryo_operators::PlanExpression],
    extent: NodeExtent,
    next_depth: OriginDepth,
) -> Option<NodeDemand> {
    let parent_col = ColumnNumber::from(0_u32);
    let child_col = ColumnNumber::from(1_u32);
    if resolved.column != child_col {
        return None;
    }
    for term in terms {
        let Some(EqualityPair { left, right }) = equality_columns(steps, select, term) else {
            continue;
        };
        if left.kind != CellKind::Node || right.kind != CellKind::Node {
            continue;
        }
        let other = if left.source == resolved.source
            && left.column == parent_col
            && right.source != resolved.source
        {
            right
        } else if right.source == resolved.source
            && right.column == parent_col
            && left.source != resolved.source
        {
            left
        } else {
            continue;
        };
        let driver = select.sources.get(usize::from(other.source))?.step;
        let inner = node_origin(steps, local, driver, other.column, next_depth)?;
        return Some(NodeDemand::Children(Box::new(inner), extent));
    }
    None
}

/// Trace an `axis` output node column to its file-local origin.
fn axis_node_origin(
    steps: &Steps,
    local: &[Locality],
    axis: &AxisArguments,
    col: ColumnNumber,
    next_depth: OriginDepth,
) -> Option<NodeDemand> {
    let from_shape = shape(steps, axis.from);
    let col_idx = usize::try_from(u32::from(col)).unwrap_or(usize::MAX);
    if col_idx < shape_columns(from_shape).len() {
        return node_origin(steps, local, axis.from, col, next_depth);
    }
    let id_col = find_column_index(from_shape, ID_COLUMN)?;
    let reach = node_origin(steps, local, axis.from, id_col, next_depth)?;
    let extent = native_child_extent(steps, axis.relation)?;
    match axis_orientation(axis.direction)? {
        AxisOrientation::Ancestor => Some(NodeDemand::Above(Box::new(reach), extent)),
        AxisOrientation::Descendant => Some(NodeDemand::Below(Box::new(reach), extent)),
    }
}
