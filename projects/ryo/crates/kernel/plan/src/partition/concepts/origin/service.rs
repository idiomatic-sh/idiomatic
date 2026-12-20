//! Backward node-origin tracing and native child-extent recognition for crossing bounds.

use crate::lower::types::SchemaResolution;
use crate::partition::concepts::columns::interface::ColumnsServicePort;
use crate::partition::types::CrossingKey;
use ryo_table::table::types::ShapeColumn;

use super::interface::OriginServicePort;
use crate::expansion::types::BaseUses;
use crate::expansion::types::Steps;

use crate::partition::concepts::columns::types::{
    EqualityPair, Locality, ResolvedColumn, ShapeMatch,
};
use crate::partition::concepts::origin::types::{
    AxisOrientation, NodeDemands, OriginDepth, OriginKey,
};
use crate::partition::constants::{CHILD_COLUMN, ID_COLUMN, PARENT_COLUMN};
use crate::partition::types::{BaseUse, NodeDemand};
use instrumentation::Instruments;
use ryo_operators::compare::types::PlanExpression;
use ryo_operators::operands::types::Direction;
use ryo_operators::operator_catalog::types::AxisArguments;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::operator_catalog::types::SelectArguments;
use ryo_operators::operator_catalog::types::UnionArguments;
use ryo_operators::steps::types::StepNumber;
use ryo_relations::catalog::types::FactForm;
use ryo_relations::catalog::types::NodeExtent;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::NameText;

/// Maximum recursion depth when tracing a node column's file-local origin.
const ORIGIN_DEPTH: OriginDepth = OriginDepth(32);

/// Decrement recursion budget, returning `None` once exhausted.
const fn step_depth(depth: OriginDepth) -> Option<OriginDepth> {
    match depth.0.checked_sub(1) {
        Some(next) => Some(OriginDepth(next)),
        None => None,
    }
}

/// Borrowed graph state and active-path stack shared during backward node-origin tracing.
struct OriginTrace<'a> {
    /// Expanded rule steps being analyzed.
    steps: &'a Steps,
    /// Step locality table.
    local: &'a [Locality],
    /// Active `(step, column)` stack guarding against cycles while permitting DAG diamonds.
    active: Vec<OriginKey>,
}

/// Start a bounded origin search for one requested column.
#[derive(Debug)]
pub(super) struct OriginService<I, ColumnsOps> {
    /// Selected columns operations.
    columns: ColumnsOps,

    /// One clock covers the entire search, including recursive edges.
    instruments: I,
}

impl<ColumnsOps: ColumnsServicePort, I: Instruments> OriginService<I, ColumnsOps> {
    /// Bind the supplied recorder and direct collaborators.
    pub(super) const fn new(columns: ColumnsOps, instruments: I) -> Self {
        Self {
            columns,
            instruments,
        }
    }
    /// Return the native child extent when `source` is a catalog node-table `(parent, child)` base.
    fn detect_child_extent(&self, steps: &Steps, source: StepNumber) -> Option<NodeExtent> {
        if !matches!(
            steps[..].get(usize::from(source)),
            Some(OperatorCall::Base(_))
        ) {
            return None;
        }
        let step_shape = &steps[source];
        let [first_col, second_col, ..] = self.columns.shape_columns(step_shape) else {
            return None;
        };
        let is_parent_child = NameText::from(first_col.name.as_ref()) == PARENT_COLUMN
            && first_col.kind == CellKind::Node
            && NameText::from(second_col.name.as_ref()) == CHILD_COLUMN
            && second_col.kind == CellKind::Node;
        if !is_parent_child {
            return None;
        }
        steps[BaseUses(source)].iter().find_map(|base| match base {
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
    /// Trace `step`'s `col` with an active-path cycle guard so DAG diamonds remain traversable.
    fn node_origin_inner(
        &self,
        trace: &mut OriginTrace<'_>,
        step: StepNumber,
        col: ColumnNumber,
        depth: OriginDepth,
    ) -> Option<NodeDemand> {
        let next_depth = step_depth(depth)?;
        if Option::<&ShapeColumn>::from(self.columns.shape_column(&trace.steps[step], col))
            .map(|col_item| col_item.kind)
            != Some(CellKind::Node)
        {
            return None;
        }
        let key = OriginKey { step, column: col };
        if trace.active.contains(&key) {
            return None;
        }
        if self.columns.locality_at(trace.local, step) == Locality::Local {
            return Some(NodeDemand::Column {
                step,
                column: col,
                keys: Vec::new(),
            });
        }
        let call = trace.steps[..].get(usize::from(step))?;
        trace.active.push(key);
        let result = if let OperatorCall::Select(select) = call {
            self.select_node_origin(trace, select, col, next_depth)
        } else if let OperatorCall::Union(args) = call {
            self.union_node_origin(trace, args, col, next_depth)
        } else if let OperatorCall::Antijoin(anti) = call {
            self.node_origin_inner(trace, anti.left, col, next_depth)
        } else if let OperatorCall::Project(project) = call {
            let col_idx = usize::try_from(u32::from(col)).unwrap_or(usize::MAX);
            project
                .columns
                .get(col_idx)
                .and_then(|name| {
                    Option::<ColumnNumber>::from(self.columns.find_column_index(
                        &trace.steps[project.from],
                        NameText::from(name.as_ref()),
                    ))
                })
                .and_then(|at| self.node_origin_inner(trace, project.from, at, next_depth))
        } else if let OperatorCall::Extend(extend) = call {
            let col_idx = usize::try_from(u32::from(col)).unwrap_or(usize::MAX);
            (col_idx < self.columns.shape_columns(&trace.steps[extend.from]).len())
                .then(|| self.node_origin_inner(trace, extend.from, col, next_depth))
                .flatten()
        } else if let OperatorCall::Axis(axis) = call {
            self.axis_node_origin(trace, axis, col, next_depth)
        } else {
            None
        };
        let _popped = trace.active.pop();
        result
    }
    /// Trace a `union` output node column by unioning all branch origins.
    fn union_node_origin(
        &self,
        trace: &mut OriginTrace<'_>,
        args: &UnionArguments,
        col: ColumnNumber,
        next_depth: OriginDepth,
    ) -> Option<NodeDemand> {
        let left_shape = &trace.steps[args.left];
        let mut demands = Vec::with_capacity(2 + args.extra.len());
        for src in std::iter::once(args.left)
            .chain(std::iter::once(args.right))
            .chain(args.extra.iter().copied())
        {
            if src != args.left
                && self
                    .columns
                    .same_column_names(left_shape, &trace.steps[src])
                    != ShapeMatch::Same
            {
                return None;
            }
            demands.push(self.node_origin_inner(trace, src, col, next_depth)?);
        }
        Some(union_demands(demands))
    }
    /// Trace a `select` output node column to its file-local origin.
    fn select_node_origin(
        &self,
        trace: &mut OriginTrace<'_>,
        select: &SelectArguments,
        col: ColumnNumber,
        next_depth: OriginDepth,
    ) -> Option<NodeDemand> {
        let resolved = Option::<ResolvedColumn>::from(self.columns.select_output_column(
            trace.steps,
            select,
            col,
        ))?;
        if resolved.kind != CellKind::Node {
            return None;
        }
        let src_step = select.sources.get(usize::from(resolved.source))?.step;
        let terms = self.columns.flattened_condition(&select.condition);
        if self.columns.locality_at(trace.local, src_step) != Locality::Local {
            if let Some(origin) =
                self.node_origin_inner(trace, src_step, resolved.column, next_depth)
            {
                return Some(origin);
            }
            return self.join_equivalence_origin(trace, select, resolved, &terms.0, next_depth);
        }
        if let Some(extent) = self.detect_child_extent(trace.steps, src_step) {
            if let Some(child_origin) =
                self.child_join_origin(trace, select, resolved, &terms.0, extent, next_depth)
            {
                return Some(child_origin);
            }
            return self.join_equivalence_origin(trace, select, resolved, &terms.0, next_depth);
        }
        if let Some(equiv) =
            self.join_equivalence_origin(trace, select, resolved, &terms.0, next_depth)
        {
            return Some(equiv);
        }
        let mut keys = Vec::new();
        for term in &terms.0 {
            if let Some(key) = Option::<CrossingKey>::from(self.columns.symbol_literal_equality(
                trace.steps,
                select,
                term,
                resolved.source,
            )) {
                keys.push(key);
            }
        }
        Some(NodeDemand::Column {
            step: src_step,
            column: resolved.column,
            keys,
        })
    }
    /// Follow a join equality `resolved = other` to trace a narrower node origin from `other`'s source.
    fn join_equivalence_origin(
        &self,
        trace: &mut OriginTrace<'_>,
        select: &SelectArguments,
        resolved: ResolvedColumn,
        terms: &[&PlanExpression],
        next_depth: OriginDepth,
    ) -> Option<NodeDemand> {
        let src_step = select.sources.get(usize::from(resolved.source))?.step;
        let src_is_base = matches!(
            trace.steps[..].get(usize::from(src_step)),
            Some(OperatorCall::Base(_))
        );
        let src_is_local = self.columns.locality_at(trace.local, src_step) == Locality::Local;
        let mut fallback_local: Option<NodeDemand> = None;
        for term in terms {
            let Some(EqualityPair { left, right }) = Option::<EqualityPair>::from(
                self.columns.equality_columns(trace.steps, select, term),
            ) else {
                continue;
            };
            if left.kind != CellKind::Node || right.kind != CellKind::Node {
                continue;
            }
            let other = if left.source == resolved.source
                && left.column == resolved.column
                && right.source != resolved.source
            {
                right
            } else if right.source == resolved.source
                && right.column == resolved.column
                && left.source != resolved.source
            {
                left
            } else {
                continue;
            };
            let other_step = select.sources.get(usize::from(other.source))?.step;
            match self.columns.locality_at(trace.local, other_step) {
                Locality::Wide => {
                    if let Some(demand) =
                        self.node_origin_inner(trace, other_step, other.column, next_depth)
                    {
                        return Some(demand);
                    }
                }
                Locality::Local => {
                    let other_is_derived = !matches!(
                        trace.steps[..].get(usize::from(other_step)),
                        Some(OperatorCall::Base(_))
                    );
                    if (!src_is_local || (src_is_base && other_is_derived))
                        && fallback_local.is_none()
                    {
                        fallback_local =
                            self.node_origin_inner(trace, other_step, other.column, next_depth);
                    }
                }
            }
        }
        fallback_local
    }
    /// Trace a child-column join over a native `(parent, child)` edge table back to its parent driver.
    fn child_join_origin(
        &self,
        trace: &mut OriginTrace<'_>,
        select: &SelectArguments,
        resolved: ResolvedColumn,
        terms: &[&PlanExpression],
        extent: NodeExtent,
        next_depth: OriginDepth,
    ) -> Option<NodeDemand> {
        let parent_col = ColumnNumber::from(0_u32);
        let child_col = ColumnNumber::from(1_u32);
        if resolved.column != child_col {
            return None;
        }
        for term in terms {
            let Some(EqualityPair { left, right }) = Option::<EqualityPair>::from(
                self.columns.equality_columns(trace.steps, select, term),
            ) else {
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
            let inner = self.node_origin_inner(trace, driver, other.column, next_depth)?;
            return Some(NodeDemand::Children(Box::new(inner), extent));
        }
        None
    }
    /// Trace an `axis` output node column to its file-local origin.
    fn axis_node_origin(
        &self,
        trace: &mut OriginTrace<'_>,
        axis: &AxisArguments,
        col: ColumnNumber,
        next_depth: OriginDepth,
    ) -> Option<NodeDemand> {
        let from_shape = &trace.steps[axis.from];
        let col_idx = usize::try_from(u32::from(col)).unwrap_or(usize::MAX);
        if col_idx < self.columns.shape_columns(from_shape).len() {
            return self.node_origin_inner(trace, axis.from, col, next_depth);
        }
        let id_col =
            Option::<ColumnNumber>::from(self.columns.find_column_index(from_shape, ID_COLUMN))?;
        let reach = self.node_origin_inner(trace, axis.from, id_col, next_depth)?;
        let extent = self.detect_child_extent(trace.steps, axis.relation)?;
        match axis_orientation(axis.direction)? {
            AxisOrientation::Ancestor => Some(NodeDemand::Above(Box::new(reach), extent)),
            AxisOrientation::Descendant => Some(NodeDemand::Below(Box::new(reach), extent)),
        }
    }
}

impl<ColumnsOps: ColumnsServicePort, I: Instruments> OriginServicePort
    for OriginService<I, ColumnsOps>
{
    fn native_child_extent(
        &self,
        steps: &Steps,
        source: StepNumber,
    ) -> SchemaResolution<NodeExtent> {
        self.detect_child_extent(steps, source).into()
    }
    fn axis_orientation(&self, direction: Direction) -> SchemaResolution<AxisOrientation> {
        axis_orientation(direction).into()
    }
    fn union_demands(&self, parts: NodeDemands) -> NodeDemand {
        union_demands(parts.0)
    }

    /// Trace the requested column back through joins, projections and axes.
    fn node_origin(
        &self,
        steps: &Steps,
        local: &[Locality],
        step: StepNumber,
        col: ColumnNumber,
    ) -> SchemaResolution<NodeDemand> {
        self.instruments
            .measure(
                concat!(module_path!(), stringify!(::node_origin)).into(),
                || {
                    let mut trace = OriginTrace {
                        steps,
                        local,
                        active: Vec::new(),
                    };
                    self.node_origin_inner(&mut trace, step, col, ORIGIN_DEPTH)
                },
            )
            .into()
    }
}

/// Map an axis direction to its hierarchical orientation when ancestor or descendant.
const fn axis_orientation(direction: Direction) -> Option<AxisOrientation> {
    match direction {
        Direction::Ancestor | Direction::NearestAncestor | Direction::Parent => {
            Some(AxisOrientation::Ancestor)
        }
        Direction::Descendant | Direction::Child => Some(AxisOrientation::Descendant),
        Direction::Deep | Direction::PreviousSibling | Direction::NextSibling => None,
    }
}

/// Deduplicate and normalize a union of [`NodeDemand`] parts.
fn union_demands(parts: Vec<NodeDemand>) -> NodeDemand {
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
