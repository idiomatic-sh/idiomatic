//! Graph indexing, strongly connected components and projection walks.

use super::interface::ComponentEdgesServicePort;
use super::interface::GraphIndexBindingServicePort;
use super::interface::GraphIndexServicePort;
use super::interface::GraphPublishServicePort;
use super::interface::SeededWalkServicePort;
use crate::kernels::concepts::graph_output::interface::GraphOutputServicePort;
use crate::kernels::concepts::graph_read_binding::interface::GraphReadBindingServicePort;
use crate::kernels::concepts::graph_read_binding::interface::GraphReaderServicePort as _;
use crate::kernels::concepts::graph_read_binding::types::{GraphBuffers, GraphInput, GraphRequest};
use crate::kernels::concepts::partitions::schema::{GraphColumns, PartitionProbe, PartitionRow};
use crate::kernels::concepts::storage::schema::{
    Components, DirectedEdge, EdgeOffset, GraphFault, NodeSlot, PartitionedVertex, Vertex, Visit,
    VisitMark,
};
use crate::kernels::schema::{Adjacency, Destinations, Endpoints, GraphScratch, Search};

use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use crate::operator_catalog::concepts::row_write::schema::ProjectedRow;
use crate::operator_catalog::errors::{NoColumnNamedFault, OperatorFault};
use instrumentation::{Instruments, MeasurementCount};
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
    table::types::{CellWord, RowNumber},
};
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

/// A walk borrows the current index and the projection sink together.
pub(super) struct SeededWalkService<'a, G: GraphIndexBindingServicePort, C, F> {
    /// The worker’s observer for search resets.
    kit: &'a G::Kit,
    /// Opened partition and destination columns.
    source: &'a GraphColumns<C>,
    /// Cached discoveries for this graph.
    scratch: &'a mut GraphScratch,
    /// Projection receiving discoveries in order.
    emit: F,
}

impl<'a, G: GraphIndexBindingServicePort, C, F> SeededWalkService<'a, G, C, F> {
    /// Bind the index and destination sink for this projection.
    pub(super) const fn new<I>(
        kit: &'a I,
        source: &'a GraphColumns<C>,
        scratch: &'a mut GraphScratch,
        emit: F,
    ) -> Self
    where
        I: Instruments,
        G: GraphIndexBindingServicePort<Kit = I>,
    {
        Self {
            kit,
            source,
            scratch,
            emit,
        }
    }
}
impl<'a, G: GraphIndexBindingServicePort, C, F>
    From<(&'a G, &'a GraphColumns<C>, &'a mut GraphScratch, F)> for SeededWalkService<'a, G, C, F>
{
    fn from(
        (binding, source, scratch, emit): (&'a G, &'a GraphColumns<C>, &'a mut GraphScratch, F),
    ) -> Self {
        Self::new(binding.observer(), source, scratch, emit)
    }
}
impl<G: GraphReadBindingServicePort, C: ColumnReadServicePort, F: FnMut(CellWord)>
    SeededWalkServicePort for SeededWalkService<'_, GraphIndexBindingService<G>, C, F>
{
    fn reachable_from(self, partition: &[CellWord], origin: CellWord) -> Result<(), GraphFault> {
        let Self {
            kit,
            source: columns,
            scratch,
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
            return Ok(());
        };
        let Some(&slot) = scratch
            .edges
            .starts
            .get(&PartitionedVertex(group, Vertex(origin)))
        else {
            return Ok(());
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
            return Ok(());
        }
        let start = scratch.reached_rows.len();
        DepthFirst::new(
            kit,
            &scratch.edges,
            &mut scratch.walk,
            to,
            |word, position| {
                if let Some(row) = position {
                    scratch.reached_rows.push(row);
                }
                emit(word);
            },
        )
        .walk_seeded(group, origin)?;
        let _previous = scratch
            .runs
            .insert(slot, start.into()..scratch.reached_rows.len().into());
        Ok(())
    }
}

/// Share the same depth-first walk between full publication and seeded projections.
struct DepthFirst<'a, I, C, F> {
    /// Observer used when seeded walks reset cached search state.
    kit: &'a I,
    /// Indexed edges in their original order.
    edges: &'a Adjacency,
    /// Membership and frontier reused across origins.
    search: &'a mut Search,
    /// Destination cursor borrowed from the open graph.
    to: &'a C,
    /// Receives the word and, when available, its source row.
    emit: F,
}
impl<'a, I: Instruments, C: ColumnReadServicePort, F: FnMut(CellWord, Option<RowNumber>)>
    DepthFirst<'a, I, C, F>
{
    /// Bind the cursor and sink before visiting an origin.
    pub(super) const fn new(
        kit: &'a I,
        edges: &'a Adjacency,
        search: &'a mut Search,
        to: &'a C,
        emit: F,
    ) -> Self {
        Self {
            kit,
            edges,
            search,
            to,
            emit,
        }
    }
    /// Charge the previous search's reset only on an uncached seed.
    fn walk_seeded(self, partition: RowNumber, origin: CellWord) -> Result<(), GraphFault> {
        let span = self
            .kit
            .enter(concat!(module_path!(), stringify!(::reset_search)).into());
        let slots = reset_search(self.search);
        self.kit.leave(
            span,
            &[MeasurementCount {
                name: stringify!(previous_slots).into(),
                value: u64::try_from(usize::from(slots)).unwrap_or(u64::MAX).into(),
            }],
        );
        self.walk(partition, origin, Destinations::Reachable)
    }
    /// Walk one graph in build-139 discovery order.
    fn walk(
        self,
        partition: RowNumber,
        origin: CellWord,
        destinations: Destinations,
    ) -> Result<(), GraphFault> {
        let Self {
            edges,
            search,
            to,
            mut emit,
            ..
        } = self;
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
        Ok(())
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
/// Worker policy sharing one physical reader across adjacency, edge and walk loans.
#[derive(Clone)]
pub(super) struct GraphIndexBindingService<G: GraphReadBindingServicePort> {
    /// Recorder selected for index, traversal and publication operations.
    kit: G::Kit,
    /// Reader reused for every input loan.
    reader: G,
}
impl<I: Instruments, G: GraphReadBindingServicePort<Kit = I>> GraphIndexBindingService<G> {
    /// Bind the recorder and physical reader before the first traversal.
    pub(super) const fn new(kit: I, reader: G) -> Self {
        Self { kit, reader }
    }
}

impl<G: GraphReadBindingServicePort> GraphIndexBindingServicePort for GraphIndexBindingService<G> {
    type Kit = G::Kit;
    fn observer(&self) -> &Self::Kit {
        &self.kit
    }
    type State = ();
    type Index<'a, 'r: 'a, T: TableColumnsServicePort + 'r>
        = GraphIndexService<'a, 'r, Self, T>
    where
        Self: 'a;
    type Walk<'a, C: ColumnReadServicePort + 'a, F: FnMut(CellWord)>
        = SeededWalkService<'a, Self, C, F>
    where
        Self: 'a;
    type Publish<'a, C: ColumnReadServicePort + 'a, W: RowWriteServicePort + 'a>
        = GraphPublicationService<'a, Self, C, W>
    where
        Self: 'a;
    type Edges<'a, T: TableColumnsServicePort + 'a>
        = ComponentEdgesService<'a, Self, T>
    where
        Self: 'a;
}

/// The active source and the worker's adjacency storage are borrowed independently.
pub(super) struct GraphIndexService<'a, 'r, G: GraphIndexBindingServicePort, T> {
    /// Observe the complete build, including physical reads.
    kit: &'a G::Kit,
    /// Independently selected graph reader.
    binding: &'a G,
    /// Physical input.
    source: &'r T,
    /// Reusable adjacency storage.
    scratch: &'a mut GraphScratch,
}

impl<'a, 'r, G: GraphIndexBindingServicePort, T> GraphIndexService<'a, 'r, G, T> {
    /// Keep source cursors valid after the index build releases its scratch.
    pub(super) const fn new<I>(
        kit: &'a I,
        binding: &'a G,
        source: &'r T,
        scratch: &'a mut GraphScratch,
    ) -> Self
    where
        I: Instruments,
        G: GraphIndexBindingServicePort<Kit = I>,
    {
        Self {
            kit,
            binding,
            source,
            scratch,
        }
    }
}
impl<'a, 'r, G: GraphIndexBindingServicePort, T> From<(&'a G, &'r T, &'a mut GraphScratch)>
    for GraphIndexService<'a, 'r, G, T>
{
    fn from((binding, source, scratch): (&'a G, &'r T, &'a mut GraphScratch)) -> Self {
        Self::new(binding.observer(), binding, source, scratch)
    }
}
/// Ordered cycle edges borrow the physical input without adjacency storage.
pub(super) struct ComponentEdgesService<'a, G: GraphIndexBindingServicePort, T> {
    /// Observe validation and opening separately from iteration.
    kit: &'a G::Kit,
    /// Worker responsible for physical reads.
    binding: &'a G,
    /// Input table for cycle detection.
    source: &'a T,
}
impl<'a, G: GraphIndexBindingServicePort, T> ComponentEdgesService<'a, G, T> {
    /// Borrow the physical reader without opening an adjacency index.
    pub(super) const fn new<I>(kit: &'a I, binding: &'a G, source: &'a T) -> Self
    where
        I: Instruments,
        G: GraphIndexBindingServicePort<Kit = I>,
    {
        Self {
            kit,
            binding,
            source,
        }
    }
}
impl<'a, G: GraphIndexBindingServicePort, T> From<(&'a G, &'a T)>
    for ComponentEdgesService<'a, G, T>
{
    fn from((binding, source): (&'a G, &'a T)) -> Self {
        Self::new(binding.observer(), binding, source)
    }
}
impl<'r, G: GraphReadBindingServicePort, T: TableColumnsServicePort> GraphIndexServicePort
    for GraphIndexService<'_, 'r, GraphIndexBindingService<G>, T>
{
    type State = ();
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
            kit,
            binding,
            source,
            scratch,
        } = self;
        kit.measure(crate::kernels::constants::ADJACENCY.into(), || {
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
            } = G::Reader::from((&binding.reader, source, buffers))
                .read(GraphRequest {
                    shape,
                    start: endpoints.start,
                    end: endpoints.end,
                    partitions,
                })
                .map_err(GraphFault::Table)?;
            if keys.as_ref().len() != partitions.len()
                || scratch.partition_kinds.len() != partitions.len()
                || edges.partition_columns.len() != partitions.len()
            {
                return Err(GraphFault::ShapeMismatch);
            }
            let columns = GraphColumns {
                state: (),
                destination: to,
                keys,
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
    for ComponentEdgesService<'_, GraphIndexBindingService<G>, T>
{
    /// Validate both endpoint kinds and row bounds before lending each edge once.
    fn component_edges(
        self,
        endpoints: Endpoints<'_>,
        shape: &Shape,
    ) -> Result<impl Iterator<Item = DirectedEdge>, GraphFault> {
        // This span covers opening and validation. The cycles item also times lazy iteration.
        self.kit.measure(
            concat!(module_path!(), stringify!(::component_edges)).into(),
            || {
                let GraphInput {
                    origin: from,
                    destination: to,
                    endpoints: kinds,
                    keys,
                } = G::Reader::from((&self.binding.reader, self.source, GraphBuffers::Components))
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
                if kinds[0] != kinds[1] || !keys.as_ref().is_empty() {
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
            },
        )
    }
}
/// A full traversal borrows a physical writer for all partitions and origins.
pub(super) struct GraphPublicationService<'a, G: GraphIndexBindingServicePort, C, W> {
    /// Recorder for the publication, separate from index preparation.
    kit: &'a G::Kit,
    /// Physical destination and partition cursors.
    columns: &'a GraphColumns<C>,
    /// Adjacency and scratch retained by this worker.
    scratch: &'a mut GraphScratch,
    /// Active full-table output.
    writer: &'a mut W,
}
impl<'a, I: Instruments, G: GraphIndexBindingServicePort<Kit = I>, C, W>
    GraphPublicationService<'a, G, C, W>
{
    /// Bind the output and indexed data for a complete graph pass.
    pub(super) const fn new(
        kit: &'a I,
        columns: &'a GraphColumns<C>,
        scratch: &'a mut GraphScratch,
        writer: &'a mut W,
    ) -> Self {
        Self {
            kit,
            columns,
            scratch,
            writer,
        }
    }
}
impl<'a, G: GraphIndexBindingServicePort, C, W>
    From<(&'a G, &'a GraphColumns<C>, &'a mut GraphScratch, &'a mut W)>
    for GraphPublicationService<'a, G, C, W>
{
    fn from(
        (binding, columns, scratch, writer): (
            &'a G,
            &'a GraphColumns<C>,
            &'a mut GraphScratch,
            &'a mut W,
        ),
    ) -> Self {
        Self::new(binding.observer(), columns, scratch, writer)
    }
}
impl<G: GraphReadBindingServicePort, C: ColumnReadServicePort, W: RowWriteServicePort>
    GraphPublishServicePort for GraphPublicationService<'_, GraphIndexBindingService<G>, C, W>
{
    fn write_graph(self, destinations: Destinations) -> Result<(), GraphFault> {
        let Self {
            kit,
            columns,
            scratch,
            writer,
        } = self;
        kit.measure(
            concat!(module_path!(), stringify!(::write_graph)).into(),
            || {
                for &PartitionedVertex(partition, origin) in &scratch.edges.start_order {
                    let _reset_work = reset_search(&mut scratch.walk);
                    DepthFirst::new(
                        kit,
                        &scratch.edges,
                        &mut scratch.walk,
                        &columns.destination,
                        |word, _position| {
                            writer.emit_partitioned(
                                columns
                                    .keys
                                    .as_ref()
                                    .iter()
                                    .map(|cursor| cursor.at(partition)),
                                &scratch.partition_kinds,
                                columns.endpoints,
                                origin.0,
                                word,
                            );
                        },
                    )
                    .walk(partition, origin.0, destinations)?;
                }
                Ok(())
            },
        )
    }
}
impl<W: RowWriteServicePort> GraphOutputServicePort for W {
    /// Write a graph edge with its partition prefix from the representative row.
    fn emit_partitioned(
        &mut self,
        prefix: impl ExactSizeIterator<Item = CellWord>,
        kinds: &[CellKind],
        endpoints: [CellKind; 2],
        origin: CellWord,
        word: CellWord,
    ) {
        let width = prefix.len();
        if width == 0 {
            self.row(&[origin, word]);
        } else {
            // Supplied kinds can extend into the endpoints. Only the origin
            // position uses the first endpoint kind when no kind was supplied.
            let kind_at = |i: usize| {
                kinds.get(i).copied().unwrap_or(if i == width {
                    endpoints[0]
                } else {
                    endpoints[1]
                })
            };
            self.project_row(ProjectedRow::from((
                ProjectedRow {
                    kinds: (0..width).map(kind_at),
                    values: prefix,
                },
                ProjectedRow {
                    kinds: (width..width + 2).map(kind_at),
                    values: [origin, word].into_iter(),
                },
            )));
        }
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
