//! Graph reachability, strongly-connected components, and traversal execution helpers.
use super::interface::TraversalServicePort;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::concepts::graph_index_binding::interface::ComponentEdgesServicePort;
use crate::kernels::concepts::graph_index_binding::interface::GraphIndexBindingServicePort;
use crate::kernels::concepts::graph_index_binding::interface::GraphIndexServicePort;
use crate::kernels::concepts::graph_output::interface::GraphOutputServicePort;
use crate::kernels::concepts::graph_read_binding::interface::GraphReadBindingServicePort;
use crate::kernels::concepts::graph_read_binding::interface::GraphReaderServicePort as _;
use crate::kernels::concepts::graph_read_binding::types::{GraphBuffers, GraphInput, GraphRequest};
use crate::kernels::concepts::partitions::schema::{GraphColumns, PartitionProbe, PartitionRow};
use crate::kernels::concepts::seeded_projection::interface::{
    SeededWalkBindingServicePort, SeededWalkServicePort,
};
use crate::kernels::concepts::storage::schema::{
    Components, DirectedEdge, EdgeOffset, GraphFault, NodeSlot, PartitionedVertex, Vertex, Visit,
    VisitMark,
};
use crate::kernels::concepts::subtree_class_kernel::interface::SubtreeClassKernelServicePort as _;
use crate::kernels::concepts::traversal_binding::interface::{
    OrderedLoanServicePort as _, QueueLoanServicePort as _, TraversalBindingServicePort,
};
use crate::kernels::schema::{Adjacency, Destinations, Endpoints, GraphScratch, Search};
use crate::kernels::types::Evaluation;

use crate::operator_catalog::concepts::columns::schema::WrittenStep;

use crate::operator_catalog::concepts::ordered_dfs_execution::interface::OrderedDfsExecutionServicePort as _;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use crate::operator_catalog::concepts::row_write::schema::ProjectedRow;
use crate::operator_catalog::concepts::worklist_execution::interface::WorklistExecutionServicePort as _;
use crate::operator_catalog::errors::{NoColumnNamedFault, OperatorFault};
use crate::operator_catalog::types::OperatorCall;
use crate::operator_catalog::types::OrderedDfsArguments;
use crate::operator_catalog::types::SubtreeClassArguments;
use crate::operator_catalog::types::WorklistArguments;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prepare::types::BoundNode;
use crate::run::concepts::writer_store::interface::WriterStoreServicePort as _;
use instrumentation::Instruments;
use ryo_table::table::errors::TableError;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::ColumnName;
use ryo_table::table::types::Count;
use ryo_table::table::types::RowCount;
use ryo_table::table::types::RowHit;
use ryo_table::table_columns::interface::TableColumnsServicePort;
use ryo_table::{
    column_read::interface::ColumnReadServicePort,
    stored_read::interface::StoredReadServicePort as _,
    table::types::{CellWord, RowNumber},
    table_write::interface::TableWriteServicePort as _,
    worker_tables::interface::WorkerTablesServicePort as Tables,
};
/// Physical readers and worker state borrowed for one traversal.
pub(super) struct TraversalService<'a, 'p, 'r, 'frame, I, T, D, S: Tables + 'p + 'r, P, R> {
    /// Record the whole traversal, including opening and publishing its output.
    kit: &'a I,
    /// Input table, when requested by this operation.
    primary: Option<&'a S::Reader<'p>>,
    /// Further tables opened in the pull plan's physical order.
    extras: [Option<S::Reader<'r>>; 3],
    /// Retain the active worker's selected bindings for the lifetime of the frame.
    worker: &'a T,
    /// Frame associated with this execution.
    frame: &'a mut Evaluation<'frame, D, S, P, R>,
}
impl<'a, 'p, 'r, 'frame, I: Instruments, T, D, S: Tables + 'p + 'r, P, R>
    TraversalService<'a, 'p, 'r, 'frame, I, T, D, S, P, R>
where
    T: TraversalBindingServicePort,
    P: PlanInputsServicePort<S>,
    R: FileResourcesServicePort,
{
    /// Retain the readers and selected worker until this invocation ends.
    pub(super) fn new(
        kit: &'a I,
        worker: &'a T,
        frame: &'a mut Evaluation<'frame, D, S, P, R>,
        primary: Option<&'a S::Reader<'p>>,
        extras: [Option<S::Reader<'r>>; 3],
    ) -> Self {
        Self {
            kit,
            primary,
            extras,
            worker,
            frame,
        }
    }
}
impl<'p, 'r, 'frame, I: Instruments, T, D, S: Tables + 'frame + 'p + 'r, P, R> TraversalServicePort
    for TraversalService<'_, 'p, 'r, 'frame, I, T, D, S, P, R>
where
    T: TraversalBindingServicePort,
    P: PlanInputsServicePort<S>,
    R: FileResourcesServicePort,
{
    fn traverse(self, node: &BoundNode) -> Result<(), OperatorFault> {
        if let OperatorCall::OrderedDfs(args) = &node.call {
            self.ordered_dfs(node, args)
        } else if let OperatorCall::SubtreeClass(args) = &node.call {
            self.subtree_class(node, args)
        } else if let OperatorCall::Worklist(args) = &node.call {
            self.worklist(node, args)
        } else {
            Err(OperatorFault::WrongBinding)
        }
    }
}
impl<'p, 'r, 'frame, I: Instruments, T, D, S: Tables + 'frame + 'p + 'r, P, R>
    TraversalService<'_, 'p, 'r, 'frame, I, T, D, S, P, R>
where
    T: TraversalBindingServicePort,
    P: PlanInputsServicePort<S>,
    R: FileResourcesServicePort,
{
    /// Enumerate the live subtrees and their equivalence classes over already-opened readers.
    fn subtree_class(
        self,
        node: &BoundNode,
        arguments: &SubtreeClassArguments,
    ) -> Result<(), OperatorFault> {
        let Some(input) = self.primary else {
            return Err(OperatorFault::MissingInput);
        };
        let rest = match &self.extras {
            [None, None, None] => None,
            [Some(edges), Some(nodes), Some(leaves)] => Some([edges, nodes, leaves]),
            _ => return Err(OperatorFault::MissingInput),
        };
        let worker = self.worker;
        let run = self.frame;
        let shapes = &node.source_shapes;
        let result = {
            let mut out =
                run.buffers
                    .store
                    .writer(&mut run.buffers.scratch, run.node, input.rows())?;
            if let Some([edges, nodes, leaves]) = rest {
                T::Pair::from((
                    worker.pair_policy(),
                    input,
                    edges,
                    [nodes, leaves],
                    &mut out,
                ))
                .write_subtree_class(arguments, shapes)?;
            }
            out.finish()
        };
        run.output = run.buffers.store.publish_output(Some(result));
        Ok(())
    }

    /// Visit the ordered depth-first frontier over already-opened readers.
    fn ordered_dfs(
        self,
        node: &BoundNode,
        arguments: &OrderedDfsArguments,
    ) -> Result<(), OperatorFault> {
        let worker = self.worker;
        let run = self.frame;
        let (Some(roots), [Some(edges), None, None]) = (self.primary, &self.extras) else {
            return Err(OperatorFault::MissingInput);
        };
        self.kit.measure_result(
            concat!(module_path!(), stringify!(::ordered_dfs)).into(),
            || {
                let shapes = &node.source_shapes;
                let result = {
                    let mut out = run.buffers.store.writer(
                        &mut run.buffers.scratch,
                        run.node,
                        roots.rows(),
                    )?;
                    let columns = T::Pair::from((worker.pair_policy(), roots, edges, [], &mut out));
                    T::Ordered::from((columns, &mut run.buffers.scratch.ordered_walk))
                        .ordered()
                        .run_ordered_dfs(
                            arguments,
                            shapes.first().ok_or(OperatorFault::MissingInput)?,
                            shapes.get(1).ok_or(OperatorFault::MissingInput)?,
                        )?;
                    out.finish()
                };
                run.output = run.buffers.store.publish_output(Some(result));
                Ok(())
            },
        )
    }

    /// Propagate changes through the lattice until its work queue is empty.
    fn worklist(
        self,
        node: &BoundNode,
        arguments: &WorklistArguments,
    ) -> Result<(), OperatorFault> {
        let worker = self.worker;
        let run = self.frame;
        let shapes = &node.source_shapes;
        let positions = [
            WrittenStep::try_from((&arguments.written_inputs, arguments.from))?.ordinal,
            WrittenStep::try_from((&arguments.written_inputs, arguments.edges))?.ordinal,
            WrittenStep::try_from((&arguments.written_inputs, arguments.lattice))?.ordinal,
        ];
        let [Some(edges), Some(lattice), Some(roots)] = &self.extras else {
            return Err(OperatorFault::MissingInput);
        };
        let result = {
            let mut out =
                run.buffers
                    .store
                    .writer(&mut run.buffers.scratch, run.node, roots.rows())?;
            let queue = &mut run.buffers.scratch.worklist;
            let columns = T::Pair::from((worker.pair_policy(), roots, edges, [], &mut out));
            T::Queue::from((columns, lattice, queue))
                .work_queue()
                .run_worklist(arguments, shapes, positions)?;
            out.finish()
        };
        run.output = run.buffers.store.publish_output(Some(result));
        Ok(())
    }
}
/// Read a numbered node in this graph.
fn read_slot<T>(values: &[T], slot: NodeSlot) -> Result<&T, GraphFault> {
    values.get(slot.0).ok_or(GraphFault::ShapeMismatch)
}

/// Update a numbered node in this graph.
fn write_slot<T>(values: &mut [T], slot: NodeSlot) -> Result<&mut T, GraphFault> {
    values.get_mut(slot.0).ok_or(GraphFault::ShapeMismatch)
}

/// Assign a number on the first sighting and reuse that slot's allocated edge lists.
fn node_position(graph: &mut Components, word: Vertex) -> NodeSlot {
    *graph.slots.entry(word).or_insert_with(|| {
        let index = graph.nodes.len();
        graph.nodes.push(word);
        graph.cyclic.push(VisitMark::Clear);
        for directed in [&mut graph.forward, &mut graph.reverse] {
            if let Some(edges) = directed.get_mut(index) {
                edges.clear();
            } else {
                directed.push(Vec::new());
            }
        }
        NodeSlot(index)
    })
}

/// Visit forward edges to obtain finishing order, then reverse edges to mark each component.
fn mark_components(graph: &mut Components) -> Result<(), GraphFault> {
    graph.finish.clear();
    graph.walk.clear();
    for root in (0..graph.nodes.len()).map(NodeSlot) {
        if *read_slot(&graph.visited, root)? == VisitMark::Set {
            continue;
        }
        *write_slot(&mut graph.visited, root)? = VisitMark::Set;
        graph.walk.push(Visit {
            node: root,
            edge: EdgeOffset::default(),
        });
        while let Some(top) = graph.walk.last_mut() {
            if let Some(&next) = read_slot(&graph.forward, top.node)?.get(top.edge.0) {
                top.edge.0 += 1;
                if *read_slot(&graph.visited, next)? == VisitMark::Clear {
                    *write_slot(&mut graph.visited, next)? = VisitMark::Set;
                    graph.walk.push(Visit {
                        node: next,
                        edge: EdgeOffset::default(),
                    });
                }
            } else {
                graph.finish.push(top.node);
                let _: Option<Visit> = graph.walk.pop();
            }
        }
    }
    graph.visited.fill(VisitMark::Clear);
    graph.pending.clear();
    for &root in graph.finish.iter().rev() {
        if *read_slot(&graph.visited, root)? == VisitMark::Set {
            continue;
        }
        *write_slot(&mut graph.visited, root)? = VisitMark::Set;
        graph.pending.push(root);
        graph.members.clear();
        while let Some(node) = graph.pending.pop() {
            graph.members.push(node);
            for &next in read_slot(&graph.reverse, node)? {
                if *read_slot(&graph.visited, next)? == VisitMark::Clear {
                    *write_slot(&mut graph.visited, next)? = VisitMark::Set;
                    graph.pending.push(next);
                }
            }
        }
        if graph.members.len() > 1 {
            for member in &graph.members {
                *write_slot(&mut graph.cyclic, *member)? = VisitMark::Set;
            }
        }
    }
    Ok(())
}

/// Mark an endpoint once per walk and retain its identity for a proportional reset.
fn meet(search: &mut Search, vertex: Vertex) -> RowHit {
    if search.visited.insert(vertex) {
        search.touched.push(vertex);
        RowHit::Miss
    } else {
        RowHit::Hit
    }
}

/// Reset dense sets in bulk and sparse sets by their actual touched slots.
/// The return value counts the slots processed by the selected branch.
fn reset_search(search: &mut Search) -> Count {
    let touched = search.touched.len();
    let capacity = search.visited.capacity();
    let work = if touched.saturating_mul(8) >= capacity {
        search.visited.clear();
        capacity
    } else {
        for vertex in &search.touched {
            let _previously_met = search.visited.remove(vertex);
        }
        touched
    };
    search.touched.clear();
    search.stack.clear();
    search.found.clear();
    work.into()
}

/// Check the full source is addressable before writing any output.
fn last_row(rows: RowCount) -> Result<Option<RowNumber>, GraphFault> {
    usize::from(rows)
        .checked_sub(1)
        .map(|last| {
            u32::try_from(last)
                .map(RowNumber::from)
                .map_err(|_missing| GraphFault::ShapeMismatch)
        })
        .transpose()
}

/// Reuse the index and cached discoveries across all origins in the projection.
pub(crate) struct IndexedSeeds<'a, C> {
    /// The index and its cached row positions.
    scratch: &'a mut GraphScratch,
    /// Cursors opened once for all origins.
    columns: &'a GraphColumns<C>,
}
impl<'a, C> From<(&'a mut GraphScratch, &'a GraphColumns<C>)> for IndexedSeeds<'a, C> {
    fn from((scratch, columns): (&'a mut GraphScratch, &'a GraphColumns<C>)) -> Self {
        Self { scratch, columns }
    }
}
impl<C: ColumnReadServicePort> SeededWalkBindingServicePort for IndexedSeeds<'_, C> {
    type Walk<'a, F: FnMut(CellWord)>
        = SeededWalk<'a, C, F>
    where
        Self: 'a;
}

/// One seeded lookup. The sink consumes discoveries as they are made.
pub(crate) struct SeededWalk<'a, C, F> {
    /// Reborrow just for this row.
    graph: IndexedSeeds<'a, C>,
    /// Projection for this driving row.
    emit: F,
}
impl<'a, C, F> From<(&'a mut IndexedSeeds<'_, C>, F)> for SeededWalk<'a, C, F> {
    fn from((graph, emit): (&'a mut IndexedSeeds<'_, C>, F)) -> Self {
        Self {
            graph: IndexedSeeds {
                scratch: graph.scratch,
                columns: graph.columns,
            },
            emit,
        }
    }
}
impl<C: ColumnReadServicePort, F: FnMut(CellWord)> SeededWalkServicePort for SeededWalk<'_, C, F> {
    fn reachable_from(self, partition: &[CellWord], origin: CellWord) -> Result<Count, GraphFault> {
        let Self {
            graph: IndexedSeeds { scratch, columns },
            mut emit,
        } = self;
        if partition.len() != columns.keys.as_ref().len() {
            return Err(GraphFault::ShapeMismatch);
        }
        let Some(group) = Option::<RowNumber>::from(PartitionProbe(
            &scratch.edges.groups,
            columns.keys.as_ref(),
            partition,
        )) else {
            return Ok(0_usize.into());
        };
        let Some(&slot) = scratch
            .edges
            .starts
            .get(&PartitionedVertex(group, Vertex(origin)))
        else {
            return Ok(0_usize.into());
        };
        let to = &columns.destination;
        if let Some(range) = scratch.runs.get(&slot) {
            for &row in scratch
                .reached_rows
                .get(usize::from(range.start)..usize::from(range.end))
                .ok_or(GraphFault::ShapeMismatch)?
            {
                emit(to.at(row));
            }
            return Ok(0_usize.into());
        }
        let start = scratch.reached_rows.len();
        let reset_work =
            DepthFirst::new(&scratch.edges, &mut scratch.walk, to, |word, position| {
                if let Some(row) = position {
                    scratch.reached_rows.push(row);
                }
                emit(word);
            })
            .walk(group, origin, Destinations::Reachable)?;
        let _previous = scratch
            .runs
            .insert(slot, start.into()..scratch.reached_rows.len().into());
        Ok(reset_work)
    }
}

/// Share the same depth-first walk between full publication and seeded projections.
struct DepthFirst<'a, C, F> {
    /// Indexed edges in their original order.
    edges: &'a Adjacency,
    /// Membership and frontier reused across origins.
    search: &'a mut Search,
    /// Destination cursor borrowed from the open graph.
    to: &'a C,
    /// Receives the word and, when available, its source row.
    emit: F,
}
impl<'a, C: ColumnReadServicePort, F: FnMut(CellWord, Option<RowNumber>)> DepthFirst<'a, C, F> {
    /// Bind the cursor and sink before visiting an origin.
    pub(super) const fn new(
        edges: &'a Adjacency,
        search: &'a mut Search,
        to: &'a C,
        emit: F,
    ) -> Self {
        Self {
            edges,
            search,
            to,
            emit,
        }
    }
    /// Walk one graph in build-139 discovery order.
    fn walk(
        self,
        partition: RowNumber,
        origin: CellWord,
        destinations: Destinations,
    ) -> Result<Count, GraphFault> {
        let Self {
            edges,
            search,
            to,
            mut emit,
        } = self;
        let reset_work = reset_search(search);
        search.stack.push(Vertex(origin));
        if destinations == Destinations::Fixed {
            let _first = meet(search, Vertex(origin));
        }
        while let Some(node) = search.stack.pop() {
            let key = PartitionedVertex(partition, node);
            if destinations == Destinations::Fixed && edges.fixed.contains(&key) {
                search.found.push(node);
            }
            if let Some(slot) = edges.starts.get(&key) {
                for &row in read_slot(&edges.outgoing, *slot)? {
                    let next = Vertex(to.at(row));
                    if meet(search, next) == RowHit::Hit {
                        continue;
                    }
                    search.stack.push(next);
                    if destinations == Destinations::Reachable {
                        emit(next.0, Some(row));
                    }
                }
            }
        }
        if destinations == Destinations::Fixed {
            search.found.sort_unstable();
            for &node in &search.found {
                emit(node.0, None);
            }
        }
        Ok(reset_work)
    }
}
/// Translate graph addressing errors into the public operator refusal.
impl From<GraphFault> for OperatorFault {
    fn from(fault: GraphFault) -> Self {
        match fault {
            GraphFault::Table(TableError::NoSuchColumn { name, shape }) => {
                OperatorFault::NoColumnNamed(Box::new(NoColumnNamedFault { name, shape }))
            }
            GraphFault::Table(_) | GraphFault::ShapeMismatch => OperatorFault::ShapeMismatch,
        }
    }
}
/// The active source and the worker's adjacency storage are borrowed independently.
pub(crate) struct GraphIndexService<'a, 'r, G, T, State> {
    /// Independently selected graph reader.
    binding: &'a G,
    /// Physical input.
    source: &'r T,
    /// Only reachability scans need an adjacency index.
    scratch: State,
}

impl<G: GraphReadBindingServicePort> GraphIndexBindingServicePort for G {
    type Index<'a, 'r: 'a, T: TableColumnsServicePort + 'r>
        = GraphIndexService<'a, 'r, G, T, &'a mut GraphScratch>
    where
        Self: 'a;
    type Seeds<'a, C: ColumnReadServicePort + 'a> = IndexedSeeds<'a, C>;
    type Edges<'a, T: TableColumnsServicePort + 'a>
        = GraphIndexService<'a, 'a, G, T, ()>
    where
        Self: 'a;
}

impl<'a, 'r, G: GraphReadBindingServicePort, T: TableColumnsServicePort, State>
    GraphIndexService<'a, 'r, G, T, State>
{
    /// The graph reader remains selected by the caller for either traversal.
    pub(super) const fn new(binding: &'a G, source: &'r T, scratch: State) -> Self {
        Self {
            binding,
            source,
            scratch,
        }
    }
}
impl<'a, 'r, G: GraphReadBindingServicePort, T: TableColumnsServicePort>
    From<(&'a G, &'r T, &'a mut GraphScratch)>
    for GraphIndexService<'a, 'r, G, T, &'a mut GraphScratch>
{
    fn from((binding, source, scratch): (&'a G, &'r T, &'a mut GraphScratch)) -> Self {
        Self::new(binding, source, scratch)
    }
}
impl<'a, G: GraphReadBindingServicePort, T: TableColumnsServicePort> From<(&'a G, &'a T)>
    for GraphIndexService<'a, 'a, G, T, ()>
{
    fn from((binding, source): (&'a G, &'a T)) -> Self {
        Self::new(binding, source, ())
    }
}
impl<'r, G: GraphReadBindingServicePort, T: TableColumnsServicePort> GraphIndexServicePort
    for GraphIndexService<'_, 'r, G, T, &mut GraphScratch>
{
    type Cursor = T::Cursor<'r>;
    /// Open and index the declared partition and endpoint columns in encounter order.
    fn index_graph(
        self,
        endpoints: Endpoints<'_>,
        partitions: &[ColumnName],
        shape: &Shape,
        destinations: Destinations,
    ) -> Result<GraphColumns<Self::Cursor>, GraphFault> {
        let Self {
            binding,
            source,
            scratch,
        } = self;
        binding
            .operation_observer()
            .measure(crate::kernels::constants::ADJACENCY.into(), || {
                scratch.runs.clear();
                scratch.reached_rows.clear();
                let edges = &mut scratch.edges;
                edges.partition_columns.clear();
                scratch.partition_kinds.clear();
                let buffers = GraphBuffers::Index {
                    positions: &mut edges.partition_columns,
                    kinds: &mut scratch.partition_kinds,
                };
                let GraphInput {
                    origin: from,
                    destination: to,
                    keys,
                    endpoints: kinds,
                } = G::Reader::from((binding, source, buffers))
                    .read(GraphRequest {
                        shape,
                        start: endpoints.start,
                        end: endpoints.end,
                        partitions,
                    })
                    .map_err(GraphFault::Table)?;
                if keys.0.as_ref().len() != partitions.len()
                    || scratch.partition_kinds.len() != partitions.len()
                    || edges.partition_columns.len() != partitions.len()
                {
                    return Err(GraphFault::ShapeMismatch);
                }
                let columns = GraphColumns {
                    destination: to,
                    keys: keys.0,
                    endpoints: kinds,
                };
                let last = last_row(source.rows())?;
                edges.groups.groups.clear();

                edges.starts.clear();
                edges.start_order.clear();
                edges.fixed.clear();
                for outgoing in &mut edges.outgoing {
                    outgoing.clear();
                }
                if let Some(last) = last {
                    for row in (0..=u32::from(last)).map(RowNumber::from) {
                        let group = RowNumber::from(PartitionRow(
                            &mut edges.groups,
                            columns.keys.as_ref(),
                            row,
                        ));
                        let from = Vertex(from.at(row));
                        let key = PartitionedVertex(group, from);
                        if destinations == Destinations::Fixed && from.0 == to.at(row) {
                            let _: bool = edges.fixed.insert(key);
                        }
                        let slot = if let Some(&slot) = edges.starts.get(&key) {
                            slot
                        } else {
                            let slot = NodeSlot(edges.starts.len());
                            let _: Option<NodeSlot> = edges.starts.insert(key, slot);
                            edges.start_order.push(key);
                            if slot.0 == edges.outgoing.len() {
                                edges.outgoing.push(Vec::new());
                            }
                            slot
                        };
                        write_slot(&mut edges.outgoing, slot)?.push(row);
                    }
                }

                Ok(columns)
            })
    }
}

impl<G: GraphReadBindingServicePort, T: TableColumnsServicePort> ComponentEdgesServicePort
    for GraphIndexService<'_, '_, G, T, ()>
{
    /// Validate both endpoint kinds and row bounds before lending each edge once.
    fn component_edges(
        self,
        endpoints: Endpoints<'_>,
        shape: &Shape,
    ) -> Result<impl Iterator<Item = DirectedEdge>, GraphFault> {
        // The cycles item times the entire scan, including consumption of these lazy cursors.
        let GraphInput {
            origin: from,
            destination: to,
            endpoints: kinds,
            keys,
        } = G::Reader::from((self.binding, self.source, GraphBuffers::Components))
            .read(GraphRequest {
                shape,
                start: endpoints.start,
                end: endpoints.end,
                partitions: &[],
            })
            .map_err(|error| {
                if matches!(error, TableError::ShapesDiffer | TableError::TooManyRows) {
                    GraphFault::ShapeMismatch
                } else {
                    GraphFault::Table(error)
                }
            })?;
        let last = last_row(self.source.rows())?;
        if kinds[0] != kinds[1] || !keys.0.as_ref().is_empty() {
            return Err(GraphFault::ShapeMismatch);
        }
        Ok(last
            .into_iter()
            .flat_map(|row| 0..=u32::from(row))
            .map(move |ordinal| {
                let row = RowNumber::from(ordinal);
                DirectedEdge {
                    origin: Vertex(from.at(row)),
                    successor: Vertex(to.at(row)),
                }
            }))
    }
}
impl<W: RowWriteServicePort> GraphOutputServicePort for W {
    /// Write a graph edge with its partition prefix from the representative row.
    fn emit_partitioned(
        &mut self,
        columns: &GraphColumns<impl ColumnReadServicePort>,
        kinds: &[CellKind],
        partition: RowNumber,
        origin: CellWord,
        word: CellWord,
    ) {
        let keys = columns.keys.as_ref();
        if keys.is_empty() {
            self.row(&[origin, word]);
        } else {
            self.project_row(ProjectedRow {
                kinds: (0..keys.len() + 2).map(|i| {
                    kinds.get(i).copied().unwrap_or(if i == keys.len() {
                        columns.endpoints[0]
                    } else {
                        columns.endpoints[1]
                    })
                }),
                values: (0..keys.len() + 2).map(|i| {
                    keys.get(i).map_or_else(
                        || if i == keys.len() { origin } else { word },
                        |cursor| cursor.at(partition),
                    )
                }),
            });
        }
    }
    /// Emit all eligible paths using the opened destination cursor and partition keys.
    fn write_graph(
        &mut self,
        scratch: &mut GraphScratch,
        columns: &GraphColumns<impl ColumnReadServicePort>,
        destinations: Destinations,
    ) -> Result<(), GraphFault> {
        for &PartitionedVertex(partition, origin) in &scratch.edges.start_order {
            let _reset_work = DepthFirst::new(
                &scratch.edges,
                &mut scratch.walk,
                &columns.destination,
                |word, _position| {
                    self.emit_partitioned(
                        columns,
                        &scratch.partition_kinds,
                        partition,
                        origin.0,
                        word,
                    );
                },
            )
            .walk(partition, origin.0, destinations)?;
        }
        Ok(())
    }
    /// Emit each vertex in a nontrivial component or with a self-edge exactly once.
    fn emit_components(
        &mut self,
        graph: &mut Components,
        edges: impl Iterator<Item = DirectedEdge>,
    ) -> Result<(), GraphFault> {
        graph.nodes.clear();
        graph.slots.clear();
        graph.cyclic.clear();
        for edge in edges {
            let origin = node_position(graph, edge.origin);
            let successor = node_position(graph, edge.successor);
            write_slot(&mut graph.forward, origin)?.push(successor);
            write_slot(&mut graph.reverse, successor)?.push(origin);
            if origin.0 == successor.0 {
                *write_slot(&mut graph.cyclic, origin)? = VisitMark::Set;
            }
        }
        if graph.nodes.is_empty() {
            return Ok(());
        }
        graph.visited.clear();
        graph.visited.resize(graph.nodes.len(), VisitMark::Clear);
        mark_components(graph)?;
        graph
            .finish
            .retain(|slot| graph.cyclic.get(slot.0) == Some(&VisitMark::Set));
        graph
            .finish
            .sort_unstable_by_key(|slot| graph.nodes.get(slot.0));
        for &slot in &graph.finish {
            let word = read_slot(&graph.nodes, slot)?.0;
            self.row(&[word, word]);
        }
        Ok(())
    }
}
