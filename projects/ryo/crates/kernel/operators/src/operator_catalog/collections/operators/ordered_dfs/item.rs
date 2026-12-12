//! Arguments of the ordered-dfs operator.
use crate::operator_catalog::concepts::arguments::types::StepInputs;
use crate::operator_catalog::concepts::columns::schema::ShapedInput;
use crate::prepare::concepts::steps::types::StepNumber;

/// `ordered-dfs`: a depth-first walk of an edge relation from each root, in the order column's order.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct OrderedDfsArguments {
    /// The roots.
    pub from: StepNumber,
    /// The root column.
    pub root: ryo_table::ColumnName,
    /// The edges.
    pub edges: StepNumber,
    /// The source column.
    pub source: ryo_table::ColumnName,
    /// The destination column.
    pub destination: ryo_table::ColumnName,
    /// The order column.
    pub order: ryo_table::ColumnName,
    /// The edge column.
    pub edge: ryo_table::ColumnName,
    /// The key columns.
    pub keys: Vec<ryo_table::ColumnName>,
    /// The column the visit's place is written to.
    pub output: ryo_table::ColumnName,
}

/// The input steps read by this call, in written order.
pub(crate) fn inputs(arguments: &OrderedDfsArguments) -> StepInputs {
    StepInputs(vec![arguments.from, arguments.edges])
}

use crate::operator_catalog::concepts::columns::service::{field, named, pick};
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::{CellKind, Shape};
/// Derive this operator’s output columns without reading any rows.
pub(crate) fn shape(
    arguments: &OrderedDfsArguments,
    shapes: &[&Shape],
) -> Result<Shape, OperatorFault> {
    let [roots, edges] = shapes else {
        return Err(OperatorFault::MissingInput);
    };
    let mut output = pick(roots, &arguments.keys)?;
    output.push(named(roots, &arguments.root)?.clone());
    for column in [&arguments.source, &arguments.destination, &arguments.edge] {
        output.push(named(edges, column)?.clone());
    }
    output.push(field(&arguments.output, CellKind::Number));
    Ok(output.into())
}

use super::types::{EdgeRange, EdgeRun, VertexHash};
use ryo_table::{CellWord, ColumnNumber, ColumnRead, RowNumber, TableColumns, TableWrite};
use std::hash::Hasher as _;

/// Row ordinals and the active depth-first walk reused across files by this worker.
#[derive(Default, Debug)]
pub(crate) struct Walk {
    /// Edge row ordinals in traversal order.
    ordered: Vec<RowNumber>,
    /// One contiguous block per partition and source; points back to the original edge rows.
    outgoing: hashbrown::HashTable<EdgeRun>,
    /// Partition columns in the root relation.
    root_columns: Vec<ColumnNumber>,
    /// Physical kinds of the complete ordered output.
    output_kinds: Vec<CellKind>,
    /// Partition columns in the edge relation.
    edge_columns: Vec<ColumnNumber>,
    /// Vertices whose outgoing edges have been scheduled.
    visited: rustc_hash::FxHashSet<CellWord>,
    /// Partition and root tuples already emitted.
    roots_seen: crate::kernels::concepts::partitions::schema::Partitions,
    /// Unconsumed edge ranges for active DFS frames.
    stack: Vec<EdgeRange>,
}

/// Shrink oversized DFS scratch buffers back to `cap` at file boundaries; small files do no work.
pub(crate) fn shrink_to_cap(walk: &mut Walk, cap: ryo_table::Count) {
    let limit = usize::from(cap);
    if walk.ordered.capacity() > limit {
        walk.ordered.clear();
        walk.ordered.shrink_to(limit);
    }
    if walk.outgoing.capacity() > limit {
        walk.outgoing.clear();
        walk.outgoing.shrink_to(limit, |entry| entry.hash.0);
    }
    if walk.visited.capacity() > limit {
        walk.visited.clear();
        walk.visited.shrink_to(limit);
    }
    if walk.roots_seen.groups.capacity() > limit {
        walk.roots_seen.groups.clear();
        walk.roots_seen
            .groups
            .shrink_to(limit, |entry| entry.hash.0);
    }
    if walk.stack.capacity() > limit {
        walk.stack.clear();
        walk.stack.shrink_to(limit);
    }
}

/// Hash a prefix once so visits to further vertices only need to add their source cell.
fn hash_prefix(columns: &[impl ColumnRead], row: RowNumber) -> rustc_hash::FxHasher {
    let mut hash = rustc_hash::FxHasher::default();
    for column in columns {
        hash.write_u64(u64::from(column.at(row)));
    }
    hash
}

/// Complete a partition prefix with the vertex whose outgoing edge range is requested.
fn vertex_hash(mut prefix: rustc_hash::FxHasher, source: CellWord) -> VertexHash {
    prefix.write_u64(u64::from(source));
    VertexHash(prefix.finish())
}

/// Sort order makes each range contiguous. Reuse the buckets across calls and store no edge cells.
fn index_runs(
    groups: &mut hashbrown::HashTable<EdgeRun>,
    ordered: &[RowNumber],
    columns: &[impl ColumnRead],
    source: &impl ColumnRead,
) {
    groups.clear();
    let mut at = 0;
    for run in ordered.chunk_by(|left, right| {
        source.at(*left) == source.at(*right)
            && columns
                .iter()
                .all(|&column| column.at(*left) == column.at(*right))
    }) {
        let Some(&first) = run.first() else { continue };
        let hash = vertex_hash(hash_prefix(columns, first), source.at(first));
        let end = at + run.len();
        let _inserted = groups.insert_unique(
            hash.0,
            EdgeRun {
                hash,
                rows: EdgeRange(at..end),
            },
            |entry| entry.hash.0,
        );
        at = end;
    }
}

/// Check the original first edge as well as its cached hash on a bucket hit.
fn edge_range(
    groups: &hashbrown::HashTable<EdgeRun>,
    ordered: &[RowNumber],
    hash: VertexHash,
    accepts: impl Fn(RowNumber) -> ryo_table::RowHit,
) -> EdgeRange {
    groups
        .find(hash.0, |group| {
            group.hash == hash
                && ordered
                    .get(group.rows.0.start)
                    .is_some_and(|&first| accepts(first) == ryo_table::RowHit::Hit)
        })
        .map_or_else(EdgeRange::default, |group| group.rows.clone())
}

/// Order a partition's outgoing edges by source and signed rank, rejecting ambiguous visits.
fn sort_edges(
    ordered: &mut Vec<RowNumber>,
    outgoing: &mut hashbrown::HashTable<EdgeRun>,
    count: ryo_table::RowCount,
    partitions: &[impl ColumnRead],
    source: &impl ColumnRead,
    rank: &impl ColumnRead,
) -> Result<(), OperatorFault> {
    let compare_rows = |left: &RowNumber, right: &RowNumber| {
        partitions
            .iter()
            .map(|&column| column.at(*left))
            .cmp(partitions.iter().map(|&column| column.at(*right)))
            .then_with(|| source.at(*left).cmp(&source.at(*right)))
            .then_with(|| {
                u64::from(rank.at(*left))
                    .cast_signed()
                    .cmp(&u64::from(rank.at(*right)).cast_signed())
            })
    };
    ordered.clear();
    for row in row_numbers(count)? {
        if u64::from(rank.at(row)) == u64::MAX {
            return Err(OperatorFault::MissingDfsOrder);
        }
        ordered.push(row);
    }
    ordered.sort_unstable_by(compare_rows);
    if ordered
        .windows(2)
        .any(|pair| matches!(pair, [left,right] if compare_rows(left,right).is_eq()))
    {
        return Err(OperatorFault::DuplicateDfsOrder);
    }
    index_runs(outgoing, ordered, partitions, source);
    Ok(())
}

/// Bind the corresponding root and edge partitions in the authored order.
fn bind_partitions(
    walk: &mut Walk,
    arguments: &OrderedDfsArguments,
    root_shape: &Shape,
    edge_shape: &Shape,
) -> Result<(), OperatorFault> {
    walk.root_columns.clear();
    walk.edge_columns.clear();
    for name in &arguments.keys {
        walk.root_columns.push(ordinal(root_shape, name)?);
        walk.edge_columns.push(ordinal(edge_shape, name)?);
    }
    let root_number = ordinal(root_shape, &arguments.root)?;
    walk.root_columns.push(root_number);
    Ok(())
}

/// A hash collision still has to match the source and every original partition cell.
fn matches_source(
    edge_columns: &[impl ColumnRead],
    first: RowNumber,
    root_columns: &[impl ColumnRead],
    root: RowNumber,
    source: std::cmp::Ordering,
) -> ryo_table::RowHit {
    if source.is_eq()
        && edge_columns
            .iter()
            .zip(root_columns)
            .all(|(&edge_col, &root_col)| edge_col.at(first) == root_col.at(root))
    {
        ryo_table::RowHit::Hit
    } else {
        ryo_table::RowHit::Miss
    }
}

/// Record output column kinds once per call, reusing the walk buffer.
fn fill_output_kinds(
    output_kinds: &mut Vec<CellKind>,
    root_columns: &[ColumnNumber],
    roots: &impl TableColumns,
    edge_outputs: [ColumnNumber; 3],
    edges: &impl TableColumns,
) {
    output_kinds.clear();
    output_kinds.extend(
        root_columns
            .iter()
            .map(|&column| roots.kind(column))
            .chain(edge_outputs.map(|number| edges.kind(number)))
            .chain([CellKind::Number]),
    );
}

/// The four non-partition cells appended for each visited DFS edge.
struct EdgeVisit {
    /// Source vertex cell of the visited edge.
    source: CellWord,
    /// Destination vertex cell of the visited edge.
    destination: CellWord,
    /// Edge identity cell.
    edge: CellWord,
    /// Zero-based visit sequence number.
    sequence: CellWord,
}

/// Append one visited edge row using already-bound root cursors and retained kinds.
fn emit_visit(
    out: &mut impl TableWrite,
    output_kinds: &[CellKind],
    bound_roots: &[impl ColumnRead],
    row: RowNumber,
    visit: &EdgeVisit,
) {
    let prefix = bound_roots.len();
    crate::operator_catalog::concepts::columns::service::append_row(
        out,
        (prefix + 4).into(),
        |column| {
            let index = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
            output_kinds.get(index).copied().unwrap_or(CellKind::Number)
        },
        |column| {
            let index = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
            if let Some(cursor) = bound_roots.get(index) {
                return cursor.at(row);
            }
            match index - prefix {
                0 => visit.source,
                1 => visit.destination,
                2 => visit.edge,
                _ => visit.sequence,
            }
        },
    );
}

use crate::operator_catalog::concepts::columns::service::{
    bind_columns, open_column, opened_columns, ordinal, row_numbers,
};
use crate::operator_catalog::concepts::columns::service::{clear_partitions, enter_partition};

/// Walk each distinct root and emit every visited edge in deterministic depth-first order.
pub(super) fn run(
    arguments: &OrderedDfsArguments,
    roots: &impl TableColumns,
    edges: &impl TableColumns,
    root_shape: &Shape,
    edge_shape: &Shape,
    out: &mut impl TableWrite,
    walk: &mut Walk,
) -> Result<(), OperatorFault> {
    bind_partitions(walk, arguments, root_shape, edge_shape)?;
    let mut root_opened = opened_columns();
    let bound_roots = bind_columns(&mut root_opened, roots, &walk.root_columns);
    let Some((root, root_partitions)) = bound_roots.as_ref().split_last() else {
        return Err(OperatorFault::ShapeMismatch);
    };
    let edge_outputs = [
        ordinal(edge_shape, &arguments.source)?,
        ordinal(edge_shape, &arguments.destination)?,
        ordinal(edge_shape, &arguments.edge)?,
    ];
    let mut edge_opened = opened_columns();
    let [source, destination, edge] =
        edge_outputs.map(|number| open_column(&mut edge_opened, edges, number));
    let order = open_column(
        &mut edge_opened,
        edges,
        ordinal(edge_shape, &arguments.order)?,
    );
    let bound_edges = bind_columns(&mut edge_opened, edges, &walk.edge_columns);
    let partitions = bound_edges.as_ref();
    fill_output_kinds(
        &mut walk.output_kinds,
        &walk.root_columns,
        roots,
        edge_outputs,
        edges,
    );
    sort_edges(
        &mut walk.ordered,
        &mut walk.outgoing,
        edges.rows(),
        partitions,
        &source,
        &order,
    )?;
    clear_partitions(&mut walk.roots_seen);
    for row in row_numbers(roots.rows())? {
        let origin = root.at(row);
        if enter_partition(&mut walk.roots_seen, bound_roots.as_ref(), row) != row {
            continue;
        }
        let partition_hash = hash_prefix(root_partitions, row);
        let neighbors = |vertex| {
            edge_range(
                &walk.outgoing,
                &walk.ordered,
                vertex_hash(partition_hash.clone(), vertex),
                |first| {
                    matches_source(
                        partitions,
                        first,
                        root_partitions,
                        row,
                        source.at(first).cmp(&vertex),
                    )
                },
            )
        };
        walk.visited.clear();
        let _: bool = walk.visited.insert(origin);
        walk.stack.clear();
        walk.stack.push(neighbors(origin));
        let mut sequence = 0_u64;
        while let Some(frame) = walk.stack.last_mut() {
            let Some(edge_index) = frame.0.next() else {
                let _: Option<EdgeRange> = walk.stack.pop();
                continue;
            };
            let Some(&current) = walk.ordered.get(edge_index) else {
                return Err(OperatorFault::ShapeMismatch);
            };
            let next = destination.at(current);
            emit_visit(
                out,
                &walk.output_kinds,
                bound_roots.as_ref(),
                row,
                &EdgeVisit {
                    source: source.at(current),
                    destination: next,
                    edge: edge.at(current),
                    sequence: CellWord::from(sequence),
                },
            );
            sequence += 1;
            if walk.visited.insert(next) {
                walk.stack.push(neighbors(next));
            }
        }
    }
    Ok(())
}

item!(OrderedDfs, OrderedDfsArguments);

impl<Owner: crate::operator_catalog::concepts::observation::interface::OperationInstruments>
    super::super::interface::OrderedDfsKernel for Owner
{
    type Arguments = OrderedDfsArguments;
    type Scratch = Walk;
    /// Visit roots and edges in the requested depth-first order.
    fn write_ordered_dfs(
        &self,
        arguments: &OrderedDfsArguments,
        roots: ShapedInput<'_, impl TableColumns>,
        edges: ShapedInput<'_, impl TableColumns>,
        out: &mut impl TableWrite,
        walk: &mut Walk,
    ) -> Result<(), OperatorFault> {
        use instrumentation::Instruments as _;
        self.operation_observer()
            .measure(concat!(module_path!(), stringify!(::run)).into(), || {
                run(
                    arguments,
                    roots.rows,
                    edges.rows,
                    roots.shape,
                    edges.shape,
                    out,
                    walk,
                )
            })
    }
}
