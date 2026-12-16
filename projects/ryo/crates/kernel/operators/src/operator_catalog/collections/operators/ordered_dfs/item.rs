//! Catalog and execution behavior for the ordered-dfs operator.
use super::types::{EdgeRange, EdgeRun, VertexHash, Walk};
use crate::kernels::concepts::columns::schema::OpenedColumns;
use crate::kernels::concepts::ordered_dfs_kernel::interface::OrderedDfsKernelServicePort;
use crate::operands::types::StepInputs;
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::concepts::columns::interface::{ColumnsServicePort, PairIo};
use crate::operator_catalog::concepts::columns::schema::RowNumbers;
use crate::operator_catalog::concepts::columns::schema::{
    DeclaredFieldIndex, NamedField, SelectedFields,
};
use crate::operator_catalog::concepts::partition_keys::interface::PartitionKeysServicePort as _;
use crate::operator_catalog::concepts::row_output::interface::RowOutputServicePort as _;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OrderedDfsArguments;
use hashbrown::HashTable;
use instrumentation::Instruments as _;
use rustc_hash::FxHasher;
use ryo_table::column_read::interface::ColumnReadServicePort as ColumnRead;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, CellWord, RowCount, RowHit, RowNumber, ShapeColumn};
use ryo_table::table_write::interface::TableWriteServicePort as TableWrite;
use std::cmp::Ordering;
use std::hash::Hasher as _;

/// The input steps read by this call, in written order.
fn inputs(arguments: &OrderedDfsArguments) -> StepInputs {
    StepInputs(vec![arguments.from, arguments.edges])
}

/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &OrderedDfsArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    let [roots, edges] = shapes else {
        return Err(OperatorFault::MissingInput);
    };
    let mut output = Vec::try_from(SelectedFields(roots, &arguments.keys))?;
    output.push(<&ShapeColumn>::try_from(NamedField(roots, &arguments.root))?.clone());
    for column in [&arguments.source, &arguments.destination, &arguments.edge] {
        output.push(<&ShapeColumn>::try_from(NamedField(edges, column))?.clone());
    }
    output.push(ShapeColumn {
        name: arguments.output.clone(),
        kind: CellKind::Number,
    });
    Ok(output.into())
}

/// Hash a prefix once so visits to further vertices only need to add their source cell.
fn hash_prefix(columns: &[impl ColumnRead], row: RowNumber) -> FxHasher {
    let mut hash = FxHasher::default();
    for column in columns {
        hash.write_u64(u64::from(column.at(row)));
    }
    hash
}

/// Complete a partition prefix with the vertex whose outgoing edge range is requested.
fn vertex_hash(mut prefix: FxHasher, source: CellWord) -> VertexHash {
    prefix.write_u64(u64::from(source));
    VertexHash(prefix.finish())
}

/// Sort order makes each range contiguous. Reuse the buckets across calls and store no edge cells.
fn index_runs(
    groups: &mut HashTable<EdgeRun>,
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
    groups: &HashTable<EdgeRun>,
    ordered: &[RowNumber],
    hash: VertexHash,
    accepts: impl Fn(RowNumber) -> RowHit,
) -> EdgeRange {
    groups
        .find(hash.0, |group| {
            group.hash == hash
                && ordered
                    .get(group.rows.0.start)
                    .is_some_and(|&first| accepts(first) == RowHit::Hit)
        })
        .map_or_else(EdgeRange::default, |group| group.rows.clone())
}

/// Order a partition's outgoing edges by source and signed rank, rejecting ambiguous visits.
fn sort_edges(
    ordered: &mut Vec<RowNumber>,
    outgoing: &mut HashTable<EdgeRun>,
    count: RowCount,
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
    for row in RowNumbers::try_from(count)? {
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
        walk.root_columns
            .push(ColumnNumber::try_from(DeclaredFieldIndex(
                root_shape, name,
            ))?);
        walk.edge_columns
            .push(ColumnNumber::try_from(DeclaredFieldIndex(
                edge_shape, name,
            ))?);
    }
    let root_number = ColumnNumber::try_from(DeclaredFieldIndex(root_shape, &arguments.root))?;
    walk.root_columns.push(root_number);
    Ok(())
}

/// A hash collision still has to match the source and every original partition cell.
fn matches_source(
    edge_columns: &[impl ColumnRead],
    first: RowNumber,
    root_columns: &[impl ColumnRead],
    root: RowNumber,
    source: Ordering,
) -> RowHit {
    if source.is_eq()
        && edge_columns
            .iter()
            .zip(root_columns)
            .all(|(&edge_col, &root_col)| edge_col.at(first) == root_col.at(root))
    {
        RowHit::Hit
    } else {
        RowHit::Miss
    }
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
    out.append_row(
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

/// Skip exhausted ranges and resume the parent frame in place.
fn next_edge(
    stack: &mut Vec<EdgeRange>,
    ordered: &[RowNumber],
) -> Result<Option<RowNumber>, OperatorFault> {
    while let Some(frame) = stack.last_mut() {
        if let Some(index) = frame.0.next() {
            return ordered
                .get(index)
                .copied()
                .map(Some)
                .ok_or(OperatorFault::ShapeMismatch);
        }
        let _exhausted = stack.pop();
    }
    Ok(None)
}
item!(OrderedDfsItem, OrderedDfs, OrderedDfsArguments);

impl<'scan, Session> OrderedDfsKernelServicePort for Session
where
    Session: ColumnsServicePort<'scan, 0>,
    Session::Writer: TableWrite,
{
    type Arguments = OrderedDfsArguments;
    type Scratch = Walk;
    /// Visit roots and edges in the requested depth-first order.
    fn write_ordered_dfs(
        &mut self,
        arguments: &OrderedDfsArguments,
        root_shape: &Shape,
        edge_shape: &Shape,
        walk: &mut Walk,
    ) -> Result<(), OperatorFault> {
        self.recorder()
            .measure(concat!(module_path!(), stringify!(::run)).into(), || {
                let PairIo {
                    left: roots,
                    right: edges,
                    related: [],
                    writer: out,
                } = self.active_pair();
                bind_partitions(walk, arguments, root_shape, edge_shape)?;
                let mut root_opened = OpenedColumns::default();
                let bound_roots = roots.bind_columns(&mut root_opened, &walk.root_columns);
                let Some((root, root_partitions)) = bound_roots.as_ref().split_last() else {
                    return Err(OperatorFault::ShapeMismatch);
                };
                let edge_outputs = [
                    ColumnNumber::try_from(DeclaredFieldIndex(edge_shape, &arguments.source))?,
                    ColumnNumber::try_from(DeclaredFieldIndex(edge_shape, &arguments.destination))?,
                    ColumnNumber::try_from(DeclaredFieldIndex(edge_shape, &arguments.edge))?,
                ];
                let mut edge_opened = OpenedColumns::default();
                let [source, destination, edge] =
                    edge_outputs.map(|number| edges.open_column(&mut edge_opened, number));
                let order = edges.open_column(
                    &mut edge_opened,
                    ColumnNumber::try_from(DeclaredFieldIndex(edge_shape, &arguments.order))?,
                );
                let bound_edges = edges.bind_columns(&mut edge_opened, &walk.edge_columns);
                let partitions = bound_edges.as_ref();
                walk.output_kinds.clear();
                walk.output_kinds.extend(
                    walk.root_columns
                        .iter()
                        .map(|&column| roots.kind(column))
                        .chain(edge_outputs.map(|number| edges.kind(number)))
                        .chain([CellKind::Number]),
                );
                sort_edges(
                    &mut walk.ordered,
                    &mut walk.outgoing,
                    edges.rows(),
                    partitions,
                    &source,
                    &order,
                )?;
                walk.roots_seen.groups.clear();
                for row in RowNumbers::try_from(roots.rows())? {
                    let origin = root.at(row);
                    if bound_roots.enter_partition(&mut walk.roots_seen, row) != row {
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
                    while let Some(current) = next_edge(&mut walk.stack, &walk.ordered)? {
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
            })
    }
}
