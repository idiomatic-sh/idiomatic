//! Graph reachability, strongly-connected components, and traversal execution helpers.
use crate::kernels::concepts::partitions::schema::{
    GraphColumns, PartitionGroup, PartitionHash, Partitions,
};
use crate::kernels::concepts::storage::schema::{
    Components, EdgeOffset, GraphFault, NodeSlot, PartitionedVertex, Vertex, Visit, VisitMark,
};
use crate::kernels::schema::{Adjacency, Destinations, Endpoints, GraphScratch, Search};
use crate::operator_catalog::collections::operators;
use crate::operator_catalog::collections::operators::ordered_dfs::item::OrderedDfsArguments;
use crate::operator_catalog::collections::operators::subtree_class::item::SubtreeClassArguments;
use crate::operator_catalog::collections::operators::worklist::item::WorklistArguments;
use crate::operator_catalog::concepts::column_cache::interface::ColumnCache as _;
use crate::operator_catalog::concepts::columns::interface::RowWrite;
use crate::operator_catalog::concepts::partition_index::interface::PartitionIndex as _;
use crate::operator_catalog::concepts::partition_output::interface::PartitionOutput as _;
use crate::operator_catalog::concepts::read_columns::interface::ReadColumns as _;
use crate::operator_catalog::concepts::tokens::types::SourceOrdinal;
use crate::operator_catalog::concepts::write_projection::interface::WriteProjection as _;
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::types::BoundNode;
use crate::run::concepts::writers::service::writer;
use crate::run::interface::Publication;
use ryo_table::{
    CellWord, ColumnName, ColumnNumber, ColumnRead as _, RowNumber, Shape, StoredRead as _,
    TableColumns, TableWrite as _, Tables, table::service::column_number,
};
use std::hash::Hasher as _;

use super::interface::TraversalKernels;
use crate::operator_catalog::collections::operators::interface::{
    OrderedDfsKernel as _, SubtreeClassKernel as _, WorklistKernel as _,
};
use crate::operator_catalog::concepts::observation::interface::OperationInstruments;
use instrumentation::Instruments as _;
impl<Owner: OperationInstruments> TraversalKernels for Owner {
    /// Enumerate the live subtrees and their equivalence classes over already-opened readers.
    fn subtree_class<D, S, P, R>(
        &self,
        run: &mut crate::kernels::types::Evaluation<'_, D, S, P, R>,
        node: &BoundNode,
        arguments: &SubtreeClassArguments,
        input: &S::Reader<'_>,
        rest: Option<super::schema::SubtreeTables<'_, '_, S>>,
    ) -> Result<(), OperatorFault>
    where
        S: Tables,
    {
        let shapes = &node.source_shapes;
        let result = {
            let mut out = writer(run.buffers, run.node, input.rows())?;
            if let Some(tables) = rest {
                self.write_subtree_class(
                    arguments,
                    input,
                    [tables.edges, tables.nodes, tables.leaves],
                    shapes,
                    &mut out,
                )?;
            }
            out.finish()
        };
        Publication::publish(run, result);
        Ok(())
    }

    /// Visit the ordered depth-first frontier over already-opened readers.
    fn ordered_dfs<D, S, P, R>(
        &self,
        run: &mut crate::kernels::types::Evaluation<'_, D, S, P, R>,
        node: &BoundNode,
        arguments: &OrderedDfsArguments,
        roots: &S::Reader<'_>,
        edges: &S::Reader<'_>,
    ) -> Result<(), OperatorFault>
    where
        S: Tables,
    {
        self.operation_observer().measure_result(
            concat!(module_path!(), stringify!(::ordered_dfs)).into(),
            || {
                let shapes = &node.source_shapes;
                let result = {
                    let mut out = writer(run.buffers, run.node, roots.rows())?;
                    self.write_ordered_dfs(
                        arguments,
                        ShapedInput {
                            rows: roots,
                            shape: shapes.first().ok_or(OperatorFault::MissingInput)?,
                        },
                        ShapedInput {
                            rows: edges,
                            shape: shapes.get(1).ok_or(OperatorFault::MissingInput)?,
                        },
                        &mut out,
                        &mut run.buffers.as_mut().ordered_walk,
                    )?;
                    out.finish()
                };
                Publication::publish(run, result);
                Ok(())
            },
        )
    }

    /// Propagate changes through the lattice until its work queue is empty.
    fn worklist<D, S, P, R>(
        &self,
        run: &mut crate::kernels::types::Evaluation<'_, D, S, P, R>,
        node: &BoundNode,
        arguments: &WorklistArguments,
        positions: [SourceOrdinal; 3],
        readers: [&S::Reader<'_>; 3],
    ) -> Result<(), OperatorFault>
    where
        S: Tables,
    {
        let shapes = &node.source_shapes;
        let [roots_position, edges_position, lattice_position] = positions;
        let [roots, edges, lattice] = readers;
        let result = {
            let mut out = writer(run.buffers, run.node, roots.rows())?;
            self.write_worklist(
                arguments,
                ShapedInput {
                    rows: roots,
                    shape: shapes
                        .get(usize::from(roots_position))
                        .ok_or(OperatorFault::ShapeMismatch)?,
                },
                ShapedInput {
                    rows: edges,
                    shape: shapes
                        .get(usize::from(edges_position))
                        .ok_or(OperatorFault::ShapeMismatch)?,
                },
                ShapedInput {
                    rows: lattice,
                    shape: shapes
                        .get(usize::from(lattice_position))
                        .ok_or(OperatorFault::ShapeMismatch)?,
                },
                &mut out,
                &mut run.buffers.as_mut().worklist,
            )?;
            out.finish()
        };
        Publication::publish(run, result);
        Ok(())
    }
}
/// Read a numbered node in this graph.
pub(crate) fn read_slot<T>(values: &[T], slot: NodeSlot) -> Result<&T, GraphFault> {
    values.get(slot.0).ok_or(GraphFault::ShapeMismatch)
}

/// Update a numbered node in this graph.
pub(crate) fn write_slot<T>(values: &mut [T], slot: NodeSlot) -> Result<&mut T, GraphFault> {
    values.get_mut(slot.0).ok_or(GraphFault::ShapeMismatch)
}

/// Emit each node in a nontrivial component or with a self-edge exactly once.
pub(crate) fn emit_components(
    graph: &mut Components,
    from: &impl ryo_table::ColumnRead,
    to: &impl ryo_table::ColumnRead,
    last: Option<RowNumber>,
    writer: &mut impl RowWrite,
) -> Result<(), GraphFault> {
    graph.nodes.clear();
    graph.slots.clear();
    graph.cyclic.clear();
    let Some(last) = last else {
        return Ok(());
    };
    for row in (0..=u32::from(last)).map(RowNumber::from) {
        let origin = node_position(graph, Vertex(from.at(row)));
        let successor = node_position(graph, Vertex(to.at(row)));
        write_slot(&mut graph.forward, origin)?.push(successor);
        write_slot(&mut graph.reverse, successor)?.push(origin);
        if origin.0 == successor.0 {
            *write_slot(&mut graph.cyclic, origin)? = VisitMark::Set;
        }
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
        writer.row(&[word, word]);
    }
    Ok(())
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
pub(crate) fn meet(search: &mut Search, vertex: Vertex) -> ryo_table::RowHit {
    if search.visited.insert(vertex) {
        search.touched.push(vertex);
        ryo_table::RowHit::Miss
    } else {
        ryo_table::RowHit::Hit
    }
}

/// Reset dense sets in bulk and sparse sets by their actual touched slots.
/// The return value counts the slots processed by the selected branch.
pub(crate) fn reset_search(search: &mut Search) -> ryo_table::Count {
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

/// Resolve a typed source column while retaining its name and shape in a refusal.
fn graph_ordinal(shape: &Shape, name: &ColumnName) -> Result<ColumnNumber, GraphFault> {
    column_number(shape, name.as_ref().into()).map_err(GraphFault::Table)
}

/// Check the full source is addressable before writing any output.
fn last_row(source: &impl TableColumns) -> Result<Option<RowNumber>, GraphFault> {
    usize::from(source.rows())
        .checked_sub(1)
        .map(|last| {
            u32::try_from(last)
                .map(RowNumber::from)
                .map_err(|_missing| GraphFault::ShapeMismatch)
        })
        .transpose()
}

/// Read the original edge rows once. Partition words precede the source in each lookup key.
pub(crate) fn traverse(
    scratch: &mut GraphScratch,
    endpoints: Endpoints<'_>,
    partitions: &[ColumnName],
    source: &impl TableColumns,
    shape: &Shape,
    writer: &mut impl RowWrite,
    destinations: Destinations,
) -> Result<(), GraphFault> {
    let columns = index(scratch, endpoints, partitions, source, shape, destinations)?;
    for &PartitionedVertex(partition, origin) in &scratch.edges.start_order {
        walk(
            &scratch.edges,
            &mut scratch.walk,
            &columns.destination,
            partition,
            origin.0,
            destinations,
            |word, _position| {
                columns.emit_partitioned(
                    writer,
                    &scratch.partition_kinds,
                    partition,
                    origin.0,
                    word,
                );
            },
        )?;
    }
    Ok(())
}

/// Physical roots and row positions retained for the current indexed traversal.
#[cfg(test)]
pub(crate) fn cached_reach(scratch: &GraphScratch) -> [ryo_table::RowCount; 2] {
    [scratch.runs.len().into(), scratch.reached_rows.len().into()]
}

/// Inspect the indexed adjacency tables during graph tests.
#[cfg(test)]
pub(crate) fn scratch_edges(scratch: &GraphScratch) -> &Adjacency {
    &scratch.edges
}

/// Inspect the traversal scratch buffers during graph tests.
#[cfg(test)]
pub(crate) fn scratch_walk(scratch: &GraphScratch) -> &Search {
    &scratch.walk
}

/// Prepare a directional index for repeated keyed closure reads of the same source.
pub(crate) fn index_reachable<'a, T>(
    scratch: &mut GraphScratch,
    endpoints: Endpoints<'_>,
    partitions: &[ColumnName],
    source: &'a T,
    shape: &Shape,
) -> Result<GraphColumns<T::Cursor<'a>>, GraphFault>
where
    T: TableColumns,
{
    index(
        scratch,
        endpoints,
        partitions,
        source,
        shape,
        Destinations::Reachable,
    )
}

/// Emit distinct reachable endpoints for one origin, including the origin only through an actual cycle.
pub(crate) fn reachable_from(
    scratch: &mut GraphScratch,
    columns: &GraphColumns<impl ryo_table::ColumnRead>,
    partition: &[CellWord],
    origin: CellWord,
    mut emit: impl FnMut(CellWord),
) -> Result<(), GraphFault> {
    if partition.len() != columns.keys.as_ref().len() {
        return Err(GraphFault::ShapeMismatch);
    }
    let Some(group) = scratch
        .edges
        .groups
        .lookup_partition(columns.keys.as_ref(), partition)
    else {
        return Ok(());
    };
    let Some(&slot) = scratch
        .edges
        .starts
        .get(&PartitionedVertex(group, Vertex(origin)))
    else {
        return Ok(());
    };
    let to = columns.destination;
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
    walk(
        &scratch.edges,
        &mut scratch.walk,
        &to,
        group,
        origin,
        Destinations::Reachable,
        |word, position| {
            if let Some(row) = position {
                scratch.reached_rows.push(row);
            }
            emit(word);
        },
    )?;
    let _previous = scratch
        .runs
        .insert(slot, start.into()..scratch.reached_rows.len().into());
    Ok(())
}

/// Keep row ordinals in original order without copying the input payload into adjacency.
pub(crate) fn index<'a, T>(
    scratch: &mut GraphScratch,
    endpoints: Endpoints<'_>,
    partitions: &[ColumnName],
    source: &'a T,
    shape: &Shape,
    destinations: Destinations,
) -> Result<GraphColumns<T::Cursor<'a>>, GraphFault>
where
    T: TableColumns,
{
    scratch.runs.clear();
    scratch.reached_rows.clear();
    let edges = &mut scratch.edges;
    edges.partition_columns.clear();
    for name in partitions {
        let position = graph_ordinal(shape, name)?;
        edges.partition_columns.push(position);
    }
    let mut opened = source.opened_columns();
    let origin = graph_ordinal(shape, endpoints.start)?;
    let from = opened.open_column(origin);
    let destination = graph_ordinal(shape, endpoints.end)?;
    let to = opened.open_column(destination);
    scratch.partition_kinds.clear();
    scratch.partition_kinds.extend(
        edges
            .partition_columns
            .iter()
            .map(|&column| source.kind(column)),
    );
    let columns = GraphColumns {
        keys: opened.bind_columns(&edges.partition_columns),
        endpoints: [source.kind(origin), source.kind(destination)],
        destination: to,
    };
    let last = last_row(source)?;

    edges.groups.clear_partitions();

    edges.starts.clear();
    edges.start_order.clear();
    edges.fixed.clear();
    for outgoing in &mut edges.outgoing {
        outgoing.clear();
    }
    if let Some(last) = last {
        for row in (0..=u32::from(last)).map(RowNumber::from) {
            let group = edges.groups.enter_partition(columns.keys.as_ref(), row);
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
}

/// Walk one graph in build-139 discovery order, sharing the implementation with full materialization.
fn walk(
    edges: &Adjacency,
    search: &mut Search,
    to: &impl ryo_table::ColumnRead,
    partition: RowNumber,
    origin: CellWord,
    destinations: Destinations,
    mut emit: impl FnMut(CellWord, Option<RowNumber>),
) -> Result<(), GraphFault> {
    let _reset_work = reset_search(search);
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
                if meet(search, next) == ryo_table::RowHit::Hit {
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

/// Emit the sorted self-pairs of nodes belonging to a nontrivial component or a self-loop.
pub(crate) fn cycles(
    scratch: &mut GraphScratch,
    endpoints: Endpoints<'_>,
    source: &impl TableColumns,
    shape: &Shape,
    writer: &mut impl RowWrite,
) -> Result<(), GraphFault> {
    let start = graph_ordinal(shape, endpoints.start)?;
    let end = graph_ordinal(shape, endpoints.end)?;
    if source.kind(start) != source.kind(end) {
        return Err(GraphFault::ShapeMismatch);
    }
    let last = last_row(source)?;
    let from = source.column(start);
    let to = source.column(end);
    emit_components(&mut scratch.components, &from, &to, last, writer)
}

/// Translate graph addressing errors into the public operator refusal.
pub(crate) fn graph_fault(fault: GraphFault) -> OperatorFault {
    match fault {
        GraphFault::Table(ryo_table::TableError::NoSuchColumn { name, shape }) => {
            OperatorFault::NoColumnNamed(Box::new(
                crate::operator_catalog::errors::NoColumnNamedFault { name, shape },
            ))
        }
        GraphFault::Table(_) | GraphFault::ShapeMismatch => OperatorFault::ShapeMismatch,
    }
}

use crate::operator_catalog::concepts::columns::schema::ShapedInput;
impl<Owner: OperationInstruments> operators::interface::GraphTraversal for Owner {
    fn reach(
        &self,
        scratch: &mut GraphScratch,
        endpoints: Endpoints<'_>,
        partitions: &[ColumnName],
        input: ShapedInput<'_, impl TableColumns>,
        out: &mut impl RowWrite,
        destinations: Destinations,
    ) -> Result<(), OperatorFault> {
        traverse(
            scratch,
            endpoints,
            partitions,
            input.rows,
            input.shape,
            out,
            destinations,
        )
        .map_err(graph_fault)
    }
    fn cyclic_vertices(
        &self,
        scratch: &mut GraphScratch,
        endpoints: Endpoints<'_>,
        input: ShapedInput<'_, impl TableColumns>,
        out: &mut impl RowWrite,
    ) -> Result<(), OperatorFault> {
        cycles(scratch, endpoints, input.rows, input.shape, out).map_err(graph_fault)
    }
}

impl crate::operator_catalog::concepts::partition_index::interface::PartitionIndex for Partitions {
    fn clear_partitions(&mut self) {
        self.groups.clear();
    }
    fn enter_partition(
        &mut self,
        columns: &[impl ryo_table::ColumnRead],
        row: RowNumber,
    ) -> RowNumber {
        if columns.is_empty() {
            return 0.into();
        }
        let hash = partition_hash(columns.iter().map(|column| column.at(row)));
        self.groups
            .entry(
                hash.0,
                |entry| {
                    entry.hash == hash
                        && columns
                            .iter()
                            .all(|column| column.at(row) == column.at(entry.first))
                },
                |entry| entry.hash.0,
            )
            .or_insert_with(|| PartitionGroup { hash, first: row })
            .get()
            .first
    }
    fn lookup_partition(
        &self,
        columns: &[impl ryo_table::ColumnRead],
        values: &[CellWord],
    ) -> Option<RowNumber> {
        if columns.is_empty() {
            return Some(0.into());
        }
        let hash = partition_hash(values.iter().copied());
        self.groups
            .find(hash.0, |entry| {
                entry.hash == hash
                    && columns
                        .iter()
                        .zip(values)
                        .all(|(column, value)| column.at(entry.first) == *value)
            })
            .map(|entry| entry.first)
    }
}

impl<C: ryo_table::ColumnRead>
    crate::operator_catalog::concepts::partition_output::interface::PartitionOutput
    for GraphColumns<C>
{
    fn emit_partitioned(
        &self,
        writer: &mut impl RowWrite,
        kinds: &[ryo_table::CellKind],
        first: RowNumber,
        origin: CellWord,
        destination: CellWord,
    ) {
        let keys = self.keys.as_ref();
        if keys.is_empty() {
            writer.row(&[origin, destination]);
            return;
        }
        let width = keys.len();
        writer.append_row(
            (width + self.endpoints.len()).into(),
            |column| {
                let index = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
                kinds.get(index).copied().unwrap_or(if index == width {
                    self.endpoints[0]
                } else {
                    self.endpoints[1]
                })
            },
            |column| {
                let index = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
                if let Some(cursor) = keys.get(index) {
                    cursor.at(first)
                } else if index == width {
                    origin
                } else {
                    destination
                }
            },
        );
    }
}

/// Hashing a supplied key follows the same sequence as hashing its table row.
fn partition_hash(words: impl Iterator<Item = CellWord>) -> PartitionHash {
    let mut hash = rustc_hash::FxHasher::default();
    for word in words {
        hash.write_u64(u64::from(word));
    }
    PartitionHash(hash.finish())
}
