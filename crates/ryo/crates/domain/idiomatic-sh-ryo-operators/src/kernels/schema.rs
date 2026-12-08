//! File-local graph storage reused by closure, fixed-point following and cycle detection.

use crate::kernels::concepts::columns::schema::{bind_columns, open_column, opened_columns};
use crate::kernels::concepts::partitions::schema::{
    GraphColumns, Partitions, clear_partitions, emit_partitioned, enter_partition, lookup_partition,
};
use crate::kernels::concepts::storage::schema::{
    Components, GraphFault, NodeSlot, PartitionedVertex, Vertex, emit as emit_components,
    read_slot, write_slot,
};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_table::{
    CellWord, ColumnName, ColumnNumber, ColumnRead as _, RowCount, RowNumber, Shape, TableColumns,
    TableWrite, table::service::column_number,
};

/// Source and destination spellings within the same input shape.
#[derive(Clone, Copy)]
pub(crate) struct Endpoints<'a> {
    /// Column holding the starting vertex.
    pub start: &'a ColumnName,
    /// Column holding its successor.
    pub end: &'a ColumnName,
}

/// Output requested by the two public reachability operators.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Destinations {
    /// Every endpoint reachable by one or more edges, in discovery order.
    Reachable,
    /// Only reachable nodes with a self-edge, sorted within each start.
    Fixed,
}

/// Worker-owned graph storage. A rebuild clears all prior memberships and reuses allocated capacity.
#[derive(Debug, Default)]
pub(crate) struct GraphScratch {
    /// Edge rows grouped by their source and ordered partition.
    edges: Adjacency,
    /// Physical partition kinds reused when writing a complete graph.
    partition_kinds: Vec<ryo_table::CellKind>,
    /// Reusable membership and DFS stack for one origin.
    walk: Search,
    /// Reachable destination row positions for roots requested from the current index.
    runs: FxHashMap<NodeSlot, std::ops::Range<RowCount>>,
    /// Consecutive discovery-ordered row positions for the cached runs.
    reached_rows: Vec<RowNumber>,
    /// Scratch arrays for full-table component numbering.
    components: Components,
}

/// Edge membership rebuilt once for a table and direction.
#[derive(Debug, Default)]
pub(crate) struct Adjacency {
    /// Partition column ordinals in written order, retained across invocations.
    pub partition_columns: Vec<ColumnNumber>,
    /// Source row identifying each partition without copying the tuple of cells.
    pub groups: Partitions,
    /// Partition and source for every vertex with at least one outgoing edge.
    pub starts: FxHashMap<PartitionedVertex, NodeSlot>,
    /// Outgoing words in input-row order for each active source slot.
    pub outgoing: Vec<Vec<RowNumber>>,
    /// Partitioned sources with explicit self-edges.
    pub fixed: FxHashSet<PartitionedVertex>,
}

/// Working memory cleared between distinct requested origins.
#[derive(Debug, Default)]
pub(crate) struct Search {
    /// Discovered destinations whose outgoing edges have not yet been visited.
    pub stack: Vec<Vertex>,
    /// Reachable words already visited from the current origin.
    pub visited: FxHashSet<Vertex>,
    /// Vertices inserted in the current walk. This avoids clearing a large retained hash table for small walks.
    pub touched: Vec<Vertex>,
    /// Reachable fixed points sorted before emission for the current source.
    pub found: Vec<Vertex>,
}

/// Mark an endpoint once per walk and retain its identity for a proportional reset.
pub(super) fn meet(search: &mut Search, vertex: Vertex) -> ryo_table::RowHit {
    if search.visited.insert(vertex) {
        search.touched.push(vertex);
        ryo_table::RowHit::Miss
    } else {
        ryo_table::RowHit::Hit
    }
}

/// Reset dense sets in bulk and sparse sets by their actual touched slots.
/// The return value counts the slots processed by the selected branch.
pub(super) fn reset_search(search: &mut Search) -> ryo_table::Count {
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
fn ordinal(shape: &Shape, name: &ColumnName) -> Result<ColumnNumber, GraphFault> {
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
    writer: &mut impl TableWrite,
    destinations: Destinations,
) -> Result<(), GraphFault> {
    let columns = index(scratch, endpoints, partitions, source, shape, destinations)?;
    #[expect(
        clippy::iter_over_hash_type,
        reason = "The original permits any origin order and preserves discovery order within each origin."
    )]
    for &PartitionedVertex(partition, origin) in scratch.edges.starts.keys() {
        walk(
            &scratch.edges,
            &mut scratch.walk,
            &columns.destination,
            partition,
            origin.0,
            destinations,
            |word, _position| {
                emit_partitioned(
                    &columns,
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
pub(crate) fn cached_reach(scratch: &GraphScratch) -> [RowCount; 2] {
    [scratch.runs.len().into(), scratch.reached_rows.len().into()]
}

/// Inspect the indexed adjacency tables during graph tests.
#[cfg(test)]
pub(super) fn scratch_edges(scratch: &GraphScratch) -> &Adjacency {
    &scratch.edges
}

/// Inspect the traversal scratch buffers during graph tests.
#[cfg(test)]
pub(super) fn scratch_walk(scratch: &GraphScratch) -> &Search {
    &scratch.walk
}

/// Prepare a directional index for repeated keyed closure reads of the same source.
pub(crate) fn index_reachable<'a, S>(
    scratch: &mut GraphScratch,
    endpoints: Endpoints<'_>,
    partitions: &[ColumnName],
    source: &'a S,
    shape: &Shape,
) -> Result<GraphColumns<S::Cursor<'a>>, GraphFault>
where
    S: TableColumns,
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
    let Some(group) = lookup_partition(&scratch.edges.groups, columns.keys.as_ref(), partition)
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
pub(super) fn index<'a, S>(
    scratch: &mut GraphScratch,
    endpoints: Endpoints<'_>,
    partitions: &[ColumnName],
    source: &'a S,
    shape: &Shape,
    destinations: Destinations,
) -> Result<GraphColumns<S::Cursor<'a>>, GraphFault>
where
    S: TableColumns,
{
    scratch.runs.clear();
    scratch.reached_rows.clear();
    let edges = &mut scratch.edges;
    edges.partition_columns.clear();
    for name in partitions {
        let position = ordinal(shape, name)?;
        edges.partition_columns.push(position);
    }
    let mut opened = opened_columns();
    let origin = ordinal(shape, endpoints.start)?;
    let from = open_column(&mut opened, source, origin);
    let destination = ordinal(shape, endpoints.end)?;
    let to = open_column(&mut opened, source, destination);
    scratch.partition_kinds.clear();
    scratch.partition_kinds.extend(
        edges
            .partition_columns
            .iter()
            .map(|&column| source.kind(column)),
    );
    let columns = GraphColumns {
        keys: bind_columns(&mut opened, source, &edges.partition_columns),
        endpoints: [source.kind(origin), source.kind(destination)],
        destination: to,
    };
    let last = last_row(source)?;

    clear_partitions(&mut edges.groups);

    edges.starts.clear();
    edges.fixed.clear();
    for outgoing in &mut edges.outgoing {
        outgoing.clear();
    }
    if let Some(last) = last {
        for row in (0..=u32::from(last)).map(RowNumber::from) {
            let group = enter_partition(&mut edges.groups, columns.keys.as_ref(), row);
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
    writer: &mut impl TableWrite,
) -> Result<(), GraphFault> {
    let start = ordinal(shape, endpoints.start)?;
    let end = ordinal(shape, endpoints.end)?;
    if source.kind(start) != source.kind(end) {
        return Err(GraphFault::ShapeMismatch);
    }
    let last = last_row(source)?;
    let from = source.column(start);
    let to = source.column(end);
    emit_components(&mut scratch.components, &from, &to, last, writer)
}

/// Translate graph addressing errors into the public operator refusal.
pub(crate) fn graph_fault(fault: GraphFault) -> crate::operator_catalog::errors::OperatorFault {
    match fault {
        GraphFault::Table(ryo_table::TableError::NoSuchColumn { name, shape }) => {
            crate::operator_catalog::errors::OperatorFault::NoColumnNamed { name, shape }
        }
        GraphFault::Table(_) | GraphFault::ShapeMismatch => {
            crate::operator_catalog::errors::OperatorFault::ShapeMismatch
        }
    }
}
