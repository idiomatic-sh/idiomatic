//! Hierarchy axis traversal over native syntax trees and materialized edge rows.
use super::interface::AxisServicePort;
use super::schema::{
    INITIAL_VISITED_SLOTS, MAX_RETAINED_VISITED_SLOTS, NodeEncounter, TreeDomainCoverage,
    VisitEpoch, VisitedCount, VisitedIndex, VisitedMask, VisitedNodes, VisitedSlot,
};
use crate::compare::types::Scalar;
use crate::kernels::concepts::axis_binding::interface::AxisBindingServicePort;
use crate::kernels::concepts::axis_binding::schema::AxisRows;
use crate::kernels::concepts::axis_plan::interface::AxisPlanServicePort;
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::operands::types::{Direction, ExistsMark, ProbeMark, RowCondition};
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::concepts::columns::interface::RowWriteServicePort;
use crate::operator_catalog::concepts::columns::schema::BorrowedIndex;
use crate::operator_catalog::concepts::columns::schema::RowNumbers;
use crate::operator_catalog::constants::{AXIS_CHILD, AXIS_ID};
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::{AxisArguments, OperatorCall as Call};
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prepare::types::{
    BoundNode, BoundSource, PreparedProgram, Producer, StepScope, TreeForm,
};
use crate::run::types::{NativeExtent, RunPhase};
use crate::steps::types::NodeAddress;
use crate::steps::types::{RelationInput, SourceOrdinal};
use instrumentation::Instruments;
use rustc_hash::FxHasher;
use ryo_relations::catalog::types::NameRef;
use ryo_relations::cells::types::NodeId;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellKind, CellWord, DirectSlice, RowNumber};
use ryo_table::table_columns::interface::TableColumnsServicePort as _;
use ryo_table::table_read::interface::TableReadServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_lookup::interface::TreeLookupServicePort as _;
use ryo_tree::tree_read::types::{Element, FileSummary};
use std::collections::VecDeque;
use std::hash::Hasher as _;
use std::ops::ControlFlow;

/// Hash a `NodeId` into a power-of-two slot index without lossy casts.
#[inline]
fn visited_index(node: NodeId, mask: VisitedMask) -> VisitedIndex {
    let mut hasher = FxHasher::default();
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
enum Links {
    /// Read parents and children from the compact file tree up to the admitted extent.
    Tree(NodeId),
    /// Use the supplied edge rows when the worker does not own their tree.
    Rows {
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
) -> Result<Option<RelationInput>, OperatorFault> {
    let producer = match node.sources.get(1) {
        Some(BoundSource::Tree {
            form: TreeForm::Edges,
            ..
        }) => node.producers.get(1),
        Some(BoundSource::Node(id)) => {
            let up = program
                .as_ref()
                .nodes
                .get(NodeAddress::from(*id).0)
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
        Some(Producer::Relation(id)) => Some(*id),
        _ => None,
    })
}

/// Direct native tree source resolved at an input ordinal of a bound node.
struct DirectTreeInput<'p> {
    /// Relation input identity backing the native tree.
    relation: RelationInput,
    /// Native tree table form (`Elements` or `Edges`).
    form: TreeForm,
    /// Physical column mapping for this tree projection.
    columns: &'p [ColumnNumber],
}

/// Resolve a direct `Tree` or single-hop `Base(Tree)` input at `ordinal` of `node`.
fn direct_tree_input<'p>(
    program: &'p PreparedProgram,
    node: &'p BoundNode,
    ordinal: SourceOrdinal,
) -> Option<DirectTreeInput<'p>> {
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
            let up = program.as_ref().nodes.get(NodeAddress::from(*id).0)?;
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

/// Maximum contiguous domain row count scanned linearly before building a postings index.
const SMALL_DOMAIN_SCAN_LIMIT: usize = 4;

/// One hierarchy policy from selection through planning and the exclusive output loan.
#[derive(Clone)]
pub(super) struct AxisService<I, P, R, W> {
    /// Recorder selected by the caller.
    kit: I,
    /// Current plan's file and tree, once selected.
    inputs: P,
    /// Opened source, optional domain and edge readers.
    readers: R,
    /// Exclusive publication target.
    writer: W,
}

/// Readers kept together for the lifetime of a single walk.
pub(super) struct AxisReaders<'scan, 'src, 'extra, S: Tables + 'src + 'extra> {
    /// Starting nodes and their original projected cells.
    input: &'scan S::Reader<'src>,
    /// Optional restriction on the destination nodes.
    domain: Option<&'scan S::Reader<'extra>>,
    /// Materialized hierarchy when native traversal is unavailable.
    edges: Option<S::Reader<'extra>>,
}
impl<I: Instruments> AxisService<I, (), (), ()> {
    /// Select the recorder before the first file is opened.
    pub(super) const fn new(kit: I) -> Self {
        Self {
            kit,
            inputs: (),
            readers: (),
            writer: (),
        }
    }
}
impl<I: Instruments> AxisBindingServicePort for AxisService<I, (), (), ()> {
    type Kit = I;
    fn observer(&self) -> &I {
        &self.kit
    }
    type Plan<'a, S, P>
        = AxisService<&'a I, &'a P, (), ()>
    where
        Self: 'a,
        S: Tables + 'a,
        P: PlanInputsServicePort<S> + 'a;
    type Walk<'scan, 'src, 'extra, S, P, W>
        = AxisService<&'scan I, &'scan P, AxisReaders<'scan, 'src, 'extra, S>, &'scan mut W>
    where
        Self: 'scan,
        'src: 'scan,
        'extra: 'scan,
        S: Tables + 'src + 'extra,
        P: PlanInputsServicePort<S> + 'scan,
        W: RowWriteServicePort + 'scan;
}
impl<'a, I: Instruments, B: AxisBindingServicePort<Kit = I>, P> From<(&'a B, &'a P)>
    for AxisService<&'a I, &'a P, (), ()>
{
    fn from((binding, inputs): (&'a B, &'a P)) -> Self {
        Self {
            kit: binding.observer(),
            inputs,
            readers: (),
            writer: (),
        }
    }
}
impl<
    'scan,
    'src: 'scan,
    'extra: 'scan,
    I: Instruments,
    B: AxisBindingServicePort<Kit = I>,
    S: Tables + 'src + 'extra,
    P,
    W,
>
    From<(
        &'scan B,
        &'scan S::Reader<'src>,
        AxisRows<&'scan S::Reader<'extra>>,
        AxisRows<S::Reader<'extra>>,
        &'scan P,
        &'scan mut W,
    )> for AxisService<&'scan I, &'scan P, AxisReaders<'scan, 'src, 'extra, S>, &'scan mut W>
{
    fn from(
        (binding, input, domain, edges, inputs, writer): (
            &'scan B,
            &'scan S::Reader<'src>,
            AxisRows<&'scan S::Reader<'extra>>,
            AxisRows<S::Reader<'extra>>,
            &'scan P,
            &'scan mut W,
        ),
    ) -> Self {
        Self {
            kit: binding.observer(),
            inputs,
            readers: AxisReaders {
                input,
                domain: domain.into(),
                edges: edges.into(),
            },
            writer,
        }
    }
}
impl<S: Tables, P: PlanInputsServicePort<S>, I, R, W> AxisPlanServicePort<S>
    for AxisService<I, &P, R, W>
{
    /// Report whether `node`'s axis `domain` (input 2) is guaranteed to admit every node reached
    /// over the native tree extent, allowing the domain table to be skipped completely.
    fn coverage(
        &self,
        program: &PreparedProgram,
        node: &BoundNode,
        args: &AxisArguments,
        extent: NativeExtent,
    ) -> TreeDomainCoverage {
        if !matches!(extent, NativeExtent::Own | NativeExtent::Whole)
            || !matches!(self.inputs.phase(), RunPhase::File(_))
        {
            return TreeDomainCoverage::Filtered;
        }
        let Ok(Some(edge_rel)) = edge_relation_input(program, node) else {
            return TreeDomainCoverage::Filtered;
        };
        let Some(dom_shape) = node.source_shapes.get(2) else {
            return TreeDomainCoverage::Filtered;
        };
        if ColumnNumber::try_from(BorrowedIndex(dom_shape, AXIS_ID)).is_err() {
            return TreeDomainCoverage::Filtered;
        }
        let Some(Producer::Node(dom_id)) = node.producers.get(2) else {
            return TreeDomainCoverage::Filtered;
        };
        let Some(dom_node) = program.as_ref().nodes.get(NodeAddress::from(*dom_id).0) else {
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
        let Ok(id_pos) = ColumnNumber::try_from(BorrowedIndex(&dom_node.shape, AXIS_ID)) else {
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
                (self.inputs.native_extent(direct.relation), extent),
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
    fn extent(
        &self,
        program: &PreparedProgram,
        node: &BoundNode,
    ) -> Result<NativeExtent, OperatorFault> {
        let edge_input = edge_relation_input(program, node)?;
        Ok(match (self.inputs.phase(), edge_input) {
            (RunPhase::File(_), Some(id)) => self.inputs.native_extent(id),
            _ => NativeExtent::Filled,
        })
    }
}
impl<'scan, 'src, 'extra, I, S, P, W>
    AxisService<&'scan I, &'scan P, AxisReaders<'scan, 'src, 'extra, S>, W>
where
    I: Instruments,
    'src: 'scan,
    'extra: 'scan,
    S: Tables + 'src + 'extra,
    P: PlanInputsServicePort<S>,
{
    /// Borrow the admitted portion of the native hierarchy.
    fn tree_links(&self, extent: NativeExtent) -> Links {
        let tree = self.inputs.tree();
        let limit = match extent {
            NativeExtent::Own => u64::from(u32::from(FileSummary::from(tree).own_end)),
            NativeExtent::Whole => {
                u64::try_from(usize::from(FileSummary::from(tree).elements)).unwrap_or(u64::MAX)
            }
            NativeExtent::Filled => 0,
        };
        Links::Tree(NodeId::from(limit))
    }

    /// Keep just the supplied reader and its two column ordinals. The store owns both postings.
    fn row_links(shape: &Shape) -> Result<Links, OperatorFault> {
        Ok(Links::Rows {
            parent: ColumnNumber::try_from(BorrowedIndex(
                shape,
                <&str>::from(NameRef::PARENT).into(),
            ))?,
            child: ColumnNumber::try_from(BorrowedIndex(shape, AXIS_CHILD))?,
        })
    }

    /// Visit an adjacency list in original row order. A matched existential can stop before reading the tail.
    fn neighbors(
        &self,
        links: &Links,
        node: NodeId,
        direction: Direction,
        mut visit: impl FnMut(NodeId) -> ControlFlow<()>,
    ) -> ControlFlow<()> {
        match links {
            Links::Rows { parent, child } => {
                let Some(source) = self.readers.edges.as_ref() else {
                    return ControlFlow::Continue(());
                };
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
            Links::Tree(limit) => {
                let tree = self.inputs.tree();
                let Ok(position) = u32::try_from(u64::from(node)) else {
                    return ControlFlow::Continue(());
                };
                if u64::from(position) < u64::from(*limit) {
                    if matches!(direction, Direction::Parent | Direction::Ancestor) {
                        let parent = u32::from(Element::from((tree, position.into())).parent);
                        if position != 0 && parent != position {
                            visit(NodeId::from(u64::from(parent)))?;
                        }
                    } else {
                        for child in self
                            .inputs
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
    fn descendants(&self, links: &Links, node: NodeId, stack: &mut Vec<NodeId>) {
        let before = stack.len();
        let _visited = self.neighbors(links, node, Direction::Child, |child| {
            stack.push(child);
            ControlFlow::Continue(())
        });
        stack.get_mut(before..).unwrap_or_default().reverse();
    }

    /// Walk parents breadth-first and emit the first admitted ancestor.
    fn nearest(
        &self,
        links: &Links,
        start: NodeId,
        seen: &mut VisitedNodes,
        queue: &mut VecDeque<NodeId>,
        allowed: impl Fn(NodeId) -> Option<NodeId>,
        mut emit: impl FnMut(NodeId),
    ) {
        queue.clear();
        queue.push_back(start);
        while let Some(candidate) = queue.pop_front() {
            if self
                .neighbors(links, candidate, Direction::Parent, |neighbor| {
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
    fn sibling(
        &self,
        links: &Links,
        start: NodeId,
        direction: Direction,
    ) -> Result<Option<NodeId>, OperatorFault> {
        let Links::Tree(limit) = links else {
            return Err(OperatorFault::WrongBinding);
        };
        let tree = self.inputs.tree();
        let Ok(id) = u32::try_from(u64::from(start)) else {
            return Ok(None);
        };
        if id == 0 || u64::from(id) >= u64::from(*limit) {
            return Ok(None);
        }
        let parent = Element::from((tree, id.into())).parent;
        if u32::from(parent) == id {
            return Ok(None);
        }
        let children = Element::from((tree, parent)).children;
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
}
impl<'scan, 'src, 'extra, I, S, P, W>
    AxisService<&'scan I, &'scan P, AxisReaders<'scan, 'src, 'extra, S>, &'scan mut W>
where
    I: Instruments,
    'src: 'scan,
    'extra: 'scan,
    S: Tables + 'src + 'extra,
    P: PlanInputsServicePort<S>,
    W: RowWriteServicePort,
{
    /// Select the domain lookup once per walk.
    fn axis_run(
        self,
        args: &AxisArguments,
        shape: &Shape,
        domain_shape: &Shape,
        links: &Links,
    ) -> Result<(), OperatorFault> {
        let domain = self.readers.domain.ok_or(OperatorFault::MissingInput)?;
        let domain_id = ColumnNumber::try_from(BorrowedIndex(domain_shape, AXIS_ID))?;
        let domain_rows = usize::from(domain.rows());
        if domain_rows <= SMALL_DOMAIN_SCAN_LIMIT {
            let cursor = domain.column(domain_id);
            return match cursor.direct_slice() {
                DirectSlice::Contiguous(slice) => {
                    let ids = slice.get(..domain_rows).unwrap_or(slice);
                    self.axis_run_filtered(args, shape, links, |node| {
                        ids.contains(&CellWord::from(u64::from(node)))
                            .then_some(node)
                    })
                }
                DirectSlice::Translated => {
                    let mut ids = [CellWord::from(u64::MAX); SMALL_DOMAIN_SCAN_LIMIT];
                    for (idx, slot) in ids.iter_mut().take(domain_rows).enumerate() {
                        if let Ok(row_u32) = u32::try_from(idx) {
                            *slot = cursor.at(RowNumber::from(row_u32));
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
    fn axis_run_filtered(
        self,
        args: &AxisArguments,
        shape: &Shape,
        links: &Links,
        allowed: impl Fn(NodeId) -> Option<NodeId>,
    ) -> Result<(), OperatorFault> {
        let input = self.readers.input;
        let writer = self.writer;
        let graph = AxisService {
            kit: self.kit,
            inputs: self.inputs,
            readers: self.readers,
            writer: (),
        };
        let src = input.column(ColumnNumber::try_from(BorrowedIndex(shape, AXIS_ID))?);
        let output_columns = input.all_columns()?;
        let mut seen = VisitedNodes::default();
        let mut stack = Vec::new();
        let mut queue = VecDeque::new();
        for row_number in RowNumbers::try_from(input.rows())? {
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
                    if let Some(candidate) = graph.sibling(links, start, args.direction)?
                        && allowed(candidate).is_some()
                    {
                        emit(candidate);
                    }
                }
                Direction::NearestAncestor => {
                    graph.nearest(links, start, &mut seen, &mut queue, &allowed, &mut emit);
                }
                Direction::Deep => {
                    let Links::Tree(_) = links else {
                        return Err(OperatorFault::WrongOperation);
                    };
                    let tree = graph.inputs.tree();
                    let Ok(origin) = u32::try_from(u64::from(start)) else {
                        continue;
                    };
                    stack.clear();
                    graph.descendants(links, start, &mut stack);
                    while let Some(candidate) = stack.pop() {
                        let position = u32::try_from(u64::from(candidate))
                            .map_err(|_overflow| OperatorFault::WrongBinding)?;
                        if u32::from(Element::from((tree, position.into())).parent) != origin
                            && allowed(candidate).is_some()
                        {
                            emit(candidate);
                            if args.exists == ExistsMark::Marked {
                                break;
                            }
                        }
                        graph.descendants(links, candidate, &mut stack);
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
                        if graph
                            .neighbors(links, candidate, direction, visit)
                            .is_break()
                        {
                            break;
                        }
                    }
                }
            }
        }
        Ok(())
    }
}
impl<'scan, 'src, 'extra, I, S, P, W> AxisServicePort<'scan>
    for AxisService<&'scan I, &'scan P, AxisReaders<'scan, 'src, 'extra, S>, &'scan mut W>
where
    I: Instruments,
    'src: 'scan,
    'extra: 'scan,
    S: Tables + 'src + 'extra,
    P: PlanInputsServicePort<S>,
    W: RowWriteServicePort,
{
    type Kit = I;
    fn observer(&self) -> &'scan I {
        self.kit
    }
    fn walk(
        self,
        program: &PreparedProgram,
        node: &BoundNode,
        args: &AxisArguments,
    ) -> Result<(), OperatorFault> {
        if usize::from(self.readers.input.rows()) == 0
            || self
                .readers
                .domain
                .is_some_and(|domain| usize::from(domain.rows()) == 0)
        {
            return Ok(());
        }
        let extent = self.extent(program, node)?;
        if self.readers.domain.is_some() {
            if matches!(extent, NativeExtent::Filled) {
                return self.run_filled(args, &node.source_shapes);
            }
            let [s0, _, s2, ..] = node.source_shapes.as_slice() else {
                return Err(OperatorFault::MissingInput);
            };
            let links = self.tree_links(extent);
            return self.axis_run(args, s0, s2, &links);
        }
        if self.coverage(program, node, args, extent) == TreeDomainCoverage::Universal {
            let Some(s0) = node.source_shapes.first() else {
                return Err(OperatorFault::MissingInput);
            };
            let links = self.tree_links(extent);
            self.axis_run_filtered(args, s0, &links, Some)?;
        }
        Ok(())
    }
    fn run_filled(self, args: &AxisArguments, shapes: &[Shape]) -> Result<(), OperatorFault> {
        if self.readers.edges.is_none() {
            return Err(OperatorFault::MissingInput);
        }
        self.kit.measure_result(
            concat!(module_path!(), stringify!(::run_filled)).into(),
            || {
                let [s0, s1, s2, ..] = shapes else {
                    return Err(OperatorFault::MissingInput);
                };
                let links = Self::row_links(s1)?;
                self.axis_run(args, s0, s2, &links)
            },
        )
    }
}
