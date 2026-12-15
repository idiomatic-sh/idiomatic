//! Hierarchy axis traversal over native syntax trees and materialized edge rows.
use crate::operands::types::{Direction, ExistsMark};
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::concepts::columns::interface::RowWriteServicePort;
use crate::operator_catalog::concepts::columns::service::{borrowed_ordinal, row_numbers};
use crate::operator_catalog::constants::{AXIS_CHILD, AXIS_ID};
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::{AxisArguments, OperatorCall as Call};
use crate::prepare::types::{BoundNode, BoundSource, PreparedProgram, TreeForm};
use crate::run::interface::PlanInputs;
use crate::run::types::{NativeExtent, RunPhase};
use ryo_relations::cells::types::NodeId;
use ryo_table::{
    column_read::interface::ColumnReadServicePort as _,
    stored_read::interface::StoredReadServicePort as _,
    table::{
        schema::{ColumnNumber, Shape},
        types::{CellKind, CellWord},
    },
    table_columns::interface::TableColumnsServicePort as _,
    table_read::interface::TableReadServicePort as TableRead,
    worker_tables::interface::WorkerTablesServicePort as Tables,
};

use std::{collections::VecDeque, hash::Hasher as _, ops::ControlFlow};

use super::schema::{
    INITIAL_VISITED_SLOTS, MAX_RETAINED_VISITED_SLOTS, NodeEncounter, VisitEpoch, VisitedCount,
    VisitedIndex, VisitedMask, VisitedNodes, VisitedSlot,
};

use super::schema::TreeDomainCoverage;
/// Hash a `NodeId` into a power-of-two slot index without lossy casts.
#[inline]
fn visited_index(node: NodeId, mask: VisitedMask) -> VisitedIndex {
    let mut hasher = rustc_hash::FxHasher::default();
    hasher.write_u64(u64::from(node));
    let mask_u64 = u64::try_from(mask.0).unwrap_or(0);
    VisitedIndex(usize::try_from(hasher.finish() & mask_u64).unwrap_or(0))
}

/// Reset the visited set in O(1) by advancing its epoch, shrinking only after oversized walks.
fn visited_clear(seen: &mut VisitedNodes) {
    if seen.visited_count.0 == 0 {
        return;
    }
    seen.visited_count = VisitedCount(0);
    if seen.node_slots.len() > MAX_RETAINED_VISITED_SLOTS {
        seen.node_slots = Vec::new();
        seen.visit_epoch = VisitEpoch(1);
        return;
    }
    let next = seen.visit_epoch.0.wrapping_add(1);
    if next == 0 {
        for slot in &mut seen.node_slots {
            slot.visit_epoch = VisitEpoch(0);
        }
        seen.visit_epoch = VisitEpoch(1);
    } else {
        seen.visit_epoch = VisitEpoch(next);
    }
}

/// Grow `seen.node_slots` to the next power of two, reinserting only active-epoch nodes.
fn visited_grow(seen: &mut VisitedNodes) {
    let next_len = if seen.node_slots.is_empty() {
        INITIAL_VISITED_SLOTS
    } else {
        seen.node_slots.len().saturating_mul(2)
    };
    let empty = VisitedSlot {
        visit_epoch: VisitEpoch(0),
        node: NodeId::from(0_u64),
    };
    let mut next = vec![empty; next_len];
    let mask = next_len - 1;
    let epoch = seen.visit_epoch;
    for slot in &seen.node_slots {
        if slot.visit_epoch != epoch {
            continue;
        }
        let mut idx = visited_index(slot.node, VisitedMask(mask)).0;
        while let Some(target) = next.get_mut(idx) {
            if target.visit_epoch != epoch {
                *target = *slot;
                break;
            }
            idx = (idx + 1) & mask;
        }
    }
    seen.node_slots = next;
}

/// Record `node` as visited in the active epoch, returning `FirstVisit` only on first encounter.
#[inline]
fn visited_insert(seen: &mut VisitedNodes, node: NodeId) -> NodeEncounter {
    if seen.node_slots.is_empty()
        || seen.visited_count.0.saturating_add(1).saturating_mul(4)
            > seen.node_slots.len().saturating_mul(3)
    {
        visited_grow(seen);
    }
    let mask = seen.node_slots.len() - 1;
    let epoch = seen.visit_epoch;
    let mut idx = visited_index(node, VisitedMask(mask)).0;
    while let Some(slot) = seen.node_slots.get_mut(idx) {
        if slot.visit_epoch != epoch {
            *slot = VisitedSlot {
                visit_epoch: epoch,
                node,
            };
            seen.visited_count = VisitedCount(seen.visited_count.0 + 1);
            return NodeEncounter::FirstVisit;
        }
        if slot.node == node {
            return NodeEncounter::AlreadyVisited;
        }
        idx = (idx + 1) & mask;
    }
    NodeEncounter::AlreadyVisited
}

/// The physical hierarchy used by this traversal. Materialized edges may have multiple parents.
pub(crate) enum Links<'a, P, R> {
    /// Read parents and children from the compact file tree up to the admitted extent.
    Tree(&'a P, NodeId),
    /// Use the supplied edge rows when the worker does not own their tree.
    Rows {
        /// Key-to-row lookup and ordered columns live with the source table.
        source: R,
        /// Column holding the parent identity.
        parent: ColumnNumber,
        /// Column holding the child identity.
        child: ColumnNumber,
    },
}

/// Resolve the underlying native `Tree` relation for an edge input (ordinal 1 on `node`).
fn edge_relation_input(
    program: &PreparedProgram,
    node: &BoundNode,
) -> Result<Option<crate::steps::types::RelationInput>, OperatorFault> {
    let producer = match node.sources.get(1) {
        Some(BoundSource::Tree {
            form: TreeForm::Edges,
            ..
        }) => node.producers.get(1),
        Some(BoundSource::Node(id)) => {
            let up = program
                .as_ref()
                .nodes
                .get(crate::prepare::concepts::demands::service::plan_index(*id).0)
                .ok_or(OperatorFault::NotRun)?;
            matches!(
                (&up.call, up.sources.first()),
                (
                    Call::Base(_),
                    Some(BoundSource::Tree {
                        form: TreeForm::Edges,
                        ..
                    })
                )
            )
            .then(|| up.producers.first())
            .flatten()
        }
        _ => None,
    };
    Ok(match producer {
        Some(crate::prepare::types::Producer::Relation(id)) => Some(*id),
        _ => None,
    })
}

/// Direct native tree source resolved at an input ordinal of a bound node.
struct DirectTreeInput<'p> {
    /// Relation input identity backing the native tree.
    relation: crate::steps::types::RelationInput,
    /// Native tree table form (`Elements` or `Edges`).
    form: TreeForm,
    /// Physical column mapping for this tree projection.
    columns: &'p [ColumnNumber],
}

/// Resolve a direct `Tree` or single-hop `Base(Tree)` input at `ordinal` of `node`.
fn direct_tree_input<'p>(
    program: &'p PreparedProgram,
    node: &'p BoundNode,
    ordinal: crate::steps::types::SourceOrdinal,
) -> Option<DirectTreeInput<'p>> {
    use crate::prepare::types::{Producer, StepScope};
    let idx = usize::from(ordinal);
    match (node.sources.get(idx), node.producers.get(idx)) {
        (Some(BoundSource::Tree { form, columns, .. }), Some(Producer::Relation(rel))) => {
            Some(DirectTreeInput {
                relation: *rel,
                form: *form,
                columns,
            })
        }
        (Some(BoundSource::Node(id)), Some(Producer::Node(prod))) if id == prod => {
            let up = program
                .as_ref()
                .nodes
                .get(crate::prepare::concepts::demands::service::plan_index(*id).0)?;
            if !matches!(up.call, Call::Base(_))
                || up.fault.is_some()
                || up.lifetime != StepScope::PerFile
            {
                return None;
            }
            let ([BoundSource::Tree { form, columns, .. }], [Producer::Relation(rel)]) =
                (up.sources.as_slice(), up.producers.as_slice())
            else {
                return None;
            };
            Some(DirectTreeInput {
                relation: *rel,
                form: *form,
                columns,
            })
        }
        _ => None,
    }
}

/// Report whether `node`'s axis `domain` (input 2) is guaranteed to admit every node reached
/// over the native tree extent, allowing the domain table to be skipped completely.
pub(crate) fn is_universal_tree_domain<S, P>(
    program: &PreparedProgram,
    node: &BoundNode,
    args: &AxisArguments,
    inputs: &P,
    extent: NativeExtent,
) -> TreeDomainCoverage
where
    S: Tables,
    P: PlanInputs<S>,
{
    use crate::compare::types::Scalar;
    use crate::kernels::concepts::recipe::types::BoundOperation;
    use crate::operands::types::{ProbeMark, RowCondition};
    use crate::prepare::types::{Producer, StepScope};
    if !matches!(extent, NativeExtent::Own | NativeExtent::Whole)
        || !matches!(inputs.phase(), RunPhase::File(_))
    {
        return TreeDomainCoverage::Filtered;
    }
    let Ok(Some(edge_rel)) = edge_relation_input(program, node) else {
        return TreeDomainCoverage::Filtered;
    };
    let Some(dom_shape) = node.source_shapes.get(2) else {
        return TreeDomainCoverage::Filtered;
    };
    if borrowed_ordinal(dom_shape, AXIS_ID).is_err() {
        return TreeDomainCoverage::Filtered;
    }
    let Some(Producer::Node(dom_id)) = node.producers.get(2) else {
        return TreeDomainCoverage::Filtered;
    };
    let Some(dom_node) = program
        .as_ref()
        .nodes
        .get(crate::prepare::concepts::demands::service::plan_index(*dom_id).0)
    else {
        return TreeDomainCoverage::Filtered;
    };
    if dom_node.fault.is_some() || dom_node.lifetime != StepScope::PerFile {
        return TreeDomainCoverage::Filtered;
    }
    // Unwrap a single-hop unfiltered Select projecting `id` from `Edges.child` or `Elements.id`.
    let Call::Select(sel) = &dom_node.call else {
        return TreeDomainCoverage::Filtered;
    };
    if sel.sources.len() != 1
        || !matches!(sel.condition, RowCondition::Every)
        || !matches!(sel.probe, ProbeMark::Unmarked)
    {
        return TreeDomainCoverage::Filtered;
    }
    let Some(step) = dom_node.binding.as_deref() else {
        return TreeDomainCoverage::Filtered;
    };
    let BoundOperation::Select(selection) = &step.as_ref().data else {
        return TreeDomainCoverage::Filtered;
    };
    let Ok(id_pos) = borrowed_ordinal(&dom_node.shape, AXIS_ID) else {
        return TreeDomainCoverage::Filtered;
    };
    let Some(Scalar::Column(src, logical_col, CellKind::Node)) = selection
        .values
        .get(usize::try_from(u32::from(id_pos)).unwrap_or(usize::MAX))
    else {
        return TreeDomainCoverage::Filtered;
    };
    if usize::from(*src) != 0 {
        return TreeDomainCoverage::Filtered;
    }
    let Some(direct) = direct_tree_input(program, dom_node, 0.into()) else {
        return TreeDomainCoverage::Filtered;
    };
    let physical = if direct.columns.is_empty() {
        *logical_col
    } else {
        let Ok(idx) = usize::try_from(u32::from(*logical_col)) else {
            return TreeDomainCoverage::Filtered;
        };
        let Some(&col) = direct.columns.get(idx) else {
            return TreeDomainCoverage::Filtered;
        };
        col
    };
    let covers = match (direct.form, u32::from(physical)) {
        (TreeForm::Edges, 1) => {
            direct.relation == edge_rel
                && matches!(
                    args.direction,
                    Direction::Child | Direction::Descendant | Direction::Deep
                )
        }
        (TreeForm::Elements, 0) => matches!(
            (inputs.native_extent(direct.relation), extent),
            (NativeExtent::Own, NativeExtent::Own) | (NativeExtent::Whole, NativeExtent::Whole)
        ),
        _ => false,
    };
    if covers {
        TreeDomainCoverage::Universal
    } else {
        TreeDomainCoverage::Filtered
    }
}

/// Determine whether the axis edge input can read directly from the native tree or must read rows.
pub(crate) fn axis_extent<S, P>(
    program: &PreparedProgram,
    node: &BoundNode,
    inputs: &P,
) -> Result<NativeExtent, OperatorFault>
where
    S: Tables,
    P: PlanInputs<S>,
{
    let edge_input = edge_relation_input(program, node)?;
    Ok(match (inputs.phase(), edge_input) {
        (RunPhase::File(_), Some(id)) => inputs.native_extent(id),
        _ => NativeExtent::Filled,
    })
}

/// Borrow the admitted portion of the native hierarchy.
pub(crate) fn tree_links<S, P, R>(inputs: &P, extent: NativeExtent) -> Links<'_, P, R>
where
    S: Tables,
    P: PlanInputs<S>,
{
    let tree = inputs.tree();
    let limit = match extent {
        NativeExtent::Own => u64::from(u32::from(
            ryo_tree::tree_read::types::FileSummary::from(tree).own_end,
        )),
        NativeExtent::Whole => u64::try_from(usize::from(
            ryo_tree::tree_read::types::FileSummary::from(tree).elements,
        ))
        .unwrap_or(u64::MAX),
        NativeExtent::Filled => 0,
    };
    Links::Tree(inputs, NodeId::from(limit))
}

/// Keep just the supplied reader and its two column ordinals. The store owns both postings.
fn row_links<'t, P, R>(source: R, shape: &Shape) -> Result<Links<'t, P, R>, OperatorFault> {
    Ok(Links::Rows {
        source,
        parent: borrowed_ordinal(
            shape,
            <&str>::from(ryo_relations::catalog::types::NameRef::PARENT).into(),
        )?,
        child: borrowed_ordinal(shape, AXIS_CHILD)?,
    })
}

/// Visit an adjacency list in original row order. A matched existential can stop before reading the tail.
fn neighbors<S, P, R>(
    links: &Links<'_, P, R>,
    node: NodeId,
    direction: Direction,
    mut visit: impl FnMut(NodeId) -> ControlFlow<()>,
) -> ControlFlow<()>
where
    S: Tables,
    P: PlanInputs<S>,
    R: TableRead,
{
    match links {
        Links::Rows {
            source,
            parent,
            child,
        } => {
            let (key, value) = if matches!(direction, Direction::Parent | Direction::Ancestor) {
                (*child, *parent)
            } else {
                (*parent, *child)
            };
            let endpoint = source.column(value);
            if source
                .find(key, u64::from(node).into())
                .any(|row| visit(NodeId::from(u64::from(endpoint.at(row)))).is_break())
            {
                return ControlFlow::Break(());
            }
        }
        Links::Tree(inputs, limit) => {
            let tree = inputs.tree();
            let Ok(position) = u32::try_from(u64::from(node)) else {
                return ControlFlow::Continue(());
            };
            if u64::from(position) < u64::from(*limit) {
                if matches!(direction, Direction::Parent | Direction::Ancestor) {
                    let parent = u32::from(
                        ryo_tree::tree_read::types::Element::from((tree, position.into())).parent,
                    );
                    if position != 0 && parent != position {
                        visit(NodeId::from(u64::from(parent)))?;
                    }
                } else {
                    for child in inputs
                        .tree_reader()
                        .child_rows(tree, position.into())
                        .map(u32::from)
                        .filter(|id| u64::from(*id) < u64::from(*limit))
                    {
                        visit(NodeId::from(u64::from(child)))?;
                    }
                }
            }
        }
    }
    ControlFlow::Continue(())
}

/// Push children in reverse order so the next pop descends into the first child.
fn descendants<S, P, R>(links: &Links<'_, P, R>, node: NodeId, stack: &mut Vec<NodeId>)
where
    S: Tables,
    P: PlanInputs<S>,
    R: TableRead,
{
    let before = stack.len();
    let _visited = neighbors::<S, P, R>(links, node, Direction::Child, |child| {
        stack.push(child);
        ControlFlow::Continue(())
    });
    stack.get_mut(before..).unwrap_or_default().reverse();
}

/// Walk parents breadth-first and emit the first admitted ancestor.
fn nearest<S, P, R>(
    links: &Links<'_, P, R>,
    start: NodeId,
    seen: &mut VisitedNodes,
    queue: &mut VecDeque<NodeId>,
    allowed: impl Fn(NodeId) -> Option<NodeId>,
    mut emit: impl FnMut(NodeId),
) where
    S: Tables,
    P: PlanInputs<S>,
    R: TableRead,
{
    queue.clear();
    queue.push_back(start);
    while let Some(candidate) = queue.pop_front() {
        if neighbors::<S, P, R>(links, candidate, Direction::Parent, |neighbor| {
            if visited_insert(seen, neighbor) == NodeEncounter::FirstVisit {
                if allowed(neighbor).is_some() {
                    emit(neighbor);
                    return ControlFlow::Break(());
                }
                queue.push_back(neighbor);
            }
            ControlFlow::Continue(())
        })
        .is_break()
        {
            break;
        }
    }
}

/// Siblings belong to the source tree's ordered child list.
fn sibling<S, P, R>(
    links: &Links<'_, P, R>,
    start: NodeId,
    direction: Direction,
) -> Result<Option<NodeId>, OperatorFault>
where
    S: Tables,
    P: PlanInputs<S>,
{
    let Links::Tree(inputs, limit) = links else {
        return Err(OperatorFault::WrongBinding);
    };
    let tree = inputs.tree();
    let Ok(id) = u32::try_from(u64::from(start)) else {
        return Ok(None);
    };
    if id == 0 || u64::from(id) >= u64::from(*limit) {
        return Ok(None);
    }
    let parent = ryo_tree::tree_read::types::Element::from((tree, id.into())).parent;
    if u32::from(parent) == id {
        return Ok(None);
    }
    let children = ryo_tree::tree_read::types::Element::from((tree, parent)).children;
    let offset = if direction == Direction::NextSibling {
        1
    } else {
        -1
    };
    Ok(children
        .iter()
        .position(|at| u32::from(*at) == id)
        .and_then(|at| at.checked_add_signed(offset))
        .and_then(|at| children.get(at))
        .map(|at| u64::from(u32::from(*at)).into()))
}

/// Maximum contiguous domain row count scanned linearly before building a postings index.
const SMALL_DOMAIN_SCAN_LIMIT: usize = 4;

/// Readers and output bound for a single hierarchy operation.
pub(super) struct AxisService<'scan, 'src, 'extra, I, S, P, W>
where
    S: Tables + 'src + 'extra,
{
    /// Selected recording scope.
    kit: &'scan I,
    /// Starting nodes and their original projected cells.
    input: &'scan S::Reader<'src>,
    /// Optional restriction on the destination nodes.
    domain: Option<&'scan S::Reader<'extra>>,
    /// Materialized hierarchy when native traversal is unavailable.
    edges: Option<S::Reader<'extra>>,
    /// File and native tree selected for this operation.
    inputs: &'scan P,
    /// Exclusive result destination.
    writer: &'scan mut W,
}
impl<'scan, 'src, 'extra, I, S, P, W> AxisService<'scan, 'src, 'extra, I, S, P, W>
where
    I: instrumentation::Instruments,
    'src: 'scan,
    'extra: 'scan,
    S: Tables + 'src + 'extra,
    P: PlanInputs<S>,
    W: RowWriteServicePort,
{
    /// Borrow the complete traversal context until publication.
    pub(super) fn new(
        kit: &'scan I,
        input: &'scan S::Reader<'src>,
        domain: Option<&'scan S::Reader<'extra>>,
        edges: Option<S::Reader<'extra>>,
        inputs: &'scan P,
        writer: &'scan mut W,
    ) -> Self {
        Self {
            kit,
            input,
            domain,
            edges,
            inputs,
            writer,
        }
    }
    /// Select the domain lookup once per walk.
    fn axis_run<R>(
        &mut self,
        args: &AxisArguments,
        shape: &Shape,
        domain_shape: &Shape,
        links: &Links<'_, P, R>,
    ) -> Result<(), OperatorFault>
    where
        R: TableRead,
    {
        let domain = self.domain.ok_or(OperatorFault::MissingInput)?;
        let domain_id = borrowed_ordinal(domain_shape, AXIS_ID)?;
        let domain_rows = usize::from(domain.rows());
        if domain_rows <= SMALL_DOMAIN_SCAN_LIMIT {
            let cursor = domain.column(domain_id);
            return match cursor.direct_slice() {
                ryo_table::table::types::DirectSlice::Contiguous(slice) => {
                    let ids = slice.get(..domain_rows).unwrap_or(slice);
                    self.axis_run_filtered(args, shape, links, |node| {
                        ids.contains(&CellWord::from(u64::from(node)))
                            .then_some(node)
                    })
                }
                ryo_table::table::types::DirectSlice::Translated => {
                    let mut ids = [CellWord::from(u64::MAX); SMALL_DOMAIN_SCAN_LIMIT];
                    for (idx, slot) in ids.iter_mut().take(domain_rows).enumerate() {
                        if let Ok(row_u32) = u32::try_from(idx) {
                            *slot = cursor.at(ryo_table::table::types::RowNumber::from(row_u32));
                        }
                    }
                    let slice = ids.get(..domain_rows).unwrap_or(&ids);
                    self.axis_run_filtered(args, shape, links, |node| {
                        slice
                            .contains(&CellWord::from(u64::from(node)))
                            .then_some(node)
                    })
                }
            };
        }
        self.axis_run_filtered(args, shape, links, |node| {
            domain
                .find(domain_id, u64::from(node).into())
                .next()
                .is_some()
                .then_some(node)
        })
    }

    /// Emit axis matches filtered by `allowed`, supporting both indexed domains and universal tree walks.
    fn axis_run_filtered<R>(
        &mut self,
        args: &AxisArguments,
        shape: &Shape,
        links: &Links<'_, P, R>,
        allowed: impl Fn(NodeId) -> Option<NodeId>,
    ) -> Result<(), OperatorFault>
    where
        R: TableRead,
    {
        let input = self.input;
        let writer = &mut *self.writer;
        let src = input.column(borrowed_ordinal(shape, AXIS_ID)?);
        let output_columns = input.all_columns()?;
        let mut seen = VisitedNodes::default();
        let mut stack = Vec::new();
        let mut queue = VecDeque::new();
        for row_number in row_numbers(input.rows())? {
            let start = NodeId::from(u64::from(src.at(row_number)));
            let mut emit = |candidate: NodeId| {
                let node = CellWord::from(u64::from(candidate));
                let row = input.with_field(&output_columns, row_number, CellKind::Node, node);
                RowWriteServicePort::append(writer, &row);
            };
            visited_clear(&mut seen);
            stack.clear();
            stack.push(start);
            match args.direction {
                Direction::NextSibling | Direction::PreviousSibling => {
                    if let Some(candidate) = sibling::<S, P, R>(links, start, args.direction)?
                        && allowed(candidate).is_some()
                    {
                        emit(candidate);
                    }
                }
                Direction::NearestAncestor => {
                    nearest::<S, P, R>(links, start, &mut seen, &mut queue, &allowed, &mut emit);
                }
                Direction::Deep => {
                    let Links::Tree(inputs, _) = links else {
                        return Err(OperatorFault::WrongOperation);
                    };
                    let tree = inputs.tree();
                    let Ok(origin) = u32::try_from(u64::from(start)) else {
                        continue;
                    };
                    stack.clear();
                    descendants::<S, P, R>(links, start, &mut stack);
                    while let Some(candidate) = stack.pop() {
                        let position = u32::try_from(u64::from(candidate))
                            .map_err(|_overflow| OperatorFault::WrongBinding)?;
                        if u32::from(
                            ryo_tree::tree_read::types::Element::from((tree, position.into()))
                                .parent,
                        ) != origin
                            && allowed(candidate).is_some()
                        {
                            emit(candidate);
                            if args.exists == ExistsMark::Marked {
                                break;
                            }
                        }
                        descendants::<S, P, R>(links, candidate, &mut stack);
                    }
                }
                direction @ (Direction::Parent
                | Direction::Child
                | Direction::Ancestor
                | Direction::Descendant) => {
                    let transitive =
                        matches!(direction, Direction::Ancestor | Direction::Descendant);
                    while let Some(candidate) = stack.pop() {
                        let visit = |neighbor| {
                            if visited_insert(&mut seen, neighbor) == NodeEncounter::AlreadyVisited
                            {
                                return ControlFlow::Continue(());
                            }
                            if let Some(reached) = allowed(neighbor) {
                                emit(reached);
                                if args.exists == ExistsMark::Marked {
                                    return ControlFlow::Break(());
                                }
                            }
                            if transitive {
                                stack.push(neighbor);
                            }
                            ControlFlow::Continue(())
                        };
                        if neighbors::<S, P, R>(links, candidate, direction, visit).is_break() {
                            break;
                        }
                    }
                }
            }
        }
        Ok(())
    }
}
impl<'scan, 'src, 'extra, I, S, P, W> super::interface::AxisServicePort<'scan>
    for AxisService<'scan, 'src, 'extra, I, S, P, W>
where
    I: instrumentation::Instruments,
    'src: 'scan,
    'extra: 'scan,
    S: Tables + 'src + 'extra,
    P: PlanInputs<S>,
    W: RowWriteServicePort,
{
    type Kit = I;
    fn observer(&self) -> &'scan I {
        self.kit
    }
    fn walk(
        mut self,
        program: &PreparedProgram,
        node: &BoundNode,
        args: &AxisArguments,
    ) -> Result<(), OperatorFault> {
        if usize::from(self.input.rows()) == 0
            || self
                .domain
                .is_some_and(|domain| usize::from(domain.rows()) == 0)
        {
            return Ok(());
        }
        let extent = axis_extent(program, node, self.inputs)?;
        if self.domain.is_some() {
            if matches!(extent, NativeExtent::Filled) {
                return self.run_filled(args, &node.source_shapes);
            }
            let [s0, _, s2, ..] = node.source_shapes.as_slice() else {
                return Err(OperatorFault::MissingInput);
            };
            let links = tree_links::<S, P, S::Reader<'_>>(self.inputs, extent);
            return self.axis_run(args, s0, s2, &links);
        }
        if is_universal_tree_domain(program, node, args, self.inputs, extent)
            == TreeDomainCoverage::Universal
        {
            let Some(s0) = node.source_shapes.first() else {
                return Err(OperatorFault::MissingInput);
            };
            let links = tree_links::<S, P, S::Reader<'_>>(self.inputs, extent);
            self.axis_run_filtered(args, s0, &links, Some)?;
        }
        Ok(())
    }
    fn run_filled(mut self, args: &AxisArguments, shapes: &[Shape]) -> Result<(), OperatorFault> {
        let edge_rows = self.edges.take().ok_or(OperatorFault::MissingInput)?;
        self.kit.measure_result(
            concat!(module_path!(), stringify!(::run_filled)).into(),
            || {
                let [s0, s1, s2, ..] = shapes else {
                    return Err(OperatorFault::MissingInput);
                };
                let links = row_links::<P, _>(edge_rows, s1)?;
                self.axis_run(args, s0, s2, &links)
            },
        )
    }
}
use ryo_tree::tree_lookup::interface::TreeLookupServicePort as _;
