//! Catalog and execution behavior for the ordered-dfs operator.
use super::interface::OrderedDfsKernelServicePort;
use super::schema::{EdgeOrder, EdgeVisit};
use crate::kernels::concepts::columns::schema::OpenedColumns;
use crate::kernels::concepts::partitions::schema::{PartitionPrefix, PartitionRow};
use crate::operator_catalog::collections::operators::ordered_dfs::types::{
    EdgeRange, EdgeRun, VertexHash, Walk,
};
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::concepts::columns::interface::{ColumnsServicePort, PairIo};
use crate::operator_catalog::concepts::columns::schema::DeclaredFieldIndex;
use crate::operator_catalog::concepts::columns::schema::RowNumbers;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort as _;
use crate::operator_catalog::concepts::row_write::schema::ProjectedRow;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OrderedDfsArguments;
use hashbrown::HashTable;
use instrumentation::Instruments;
use ryo_table::column_read::interface::ColumnReadServicePort as ColumnRead;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, CellWord, RowCount, RowNumber};
use ryo_table::table_write::interface::TableWriteServicePort as TableWrite;
use std::hash::Hasher as _;

/// Complete a partition prefix with the vertex whose outgoing edge range is requested.
fn vertex_hash(mut prefix: PartitionPrefix, source: CellWord) -> VertexHash {
    prefix.0.write_u64(u64::from(source));
    VertexHash(prefix.0.finish())
}

impl<C: ColumnRead> EdgeVisit<'_, C> {
    /// Resolve an output ordinal without copying the root tuple.
    fn cell(&self, column: ColumnNumber) -> CellWord {
        let index = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        if let Some(cursor) = self.roots.get(index) {
            return cursor.at(self.row);
        }
        match index - self.roots.len() {
            0 => self.source,
            1 => self.destination,
            2 => self.edge,
            _ => self.sequence,
        }
    }

    /// The visit determines the width, even if the kind list is incomplete or has extra fields.
    pub(super) fn projection(
        &self,
        kinds: &[CellKind],
    ) -> ProjectedRow<
        impl ExactSizeIterator<Item = CellKind>,
        impl ExactSizeIterator<Item = CellWord>,
    > {
        let columns = (0..self.roots.len() + 4)
            .map(|i| ColumnNumber::from(u32::try_from(i).unwrap_or(u32::MAX)));
        ProjectedRow {
            kinds: columns.clone().map(|column| {
                let ordinal = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
                kinds.get(ordinal).copied().unwrap_or(CellKind::Number)
            }),
            values: columns.map(|column| self.cell(column)),
        }
    }
}

impl<C: ColumnRead, R: ColumnRead> EdgeOrder<'_, C, R> {
    /// Check every source and partition cell on a hash collision.
    fn neighbors(
        &self,
        outgoing: &HashTable<EdgeRun>,
        ordered: &[RowNumber],
        prefix: PartitionPrefix,
        vertex: CellWord,
        row: RowNumber,
    ) -> EdgeRange {
        let hash = vertex_hash(prefix, vertex);
        outgoing
            .find(hash.0, |group| {
                group.hash == hash
                    && ordered.get(group.rows.0.start).is_some_and(|&first| {
                        self.source.at(first) == vertex
                            && self
                                .partitions
                                .iter()
                                .zip(self.roots)
                                .all(|(left, right)| left.at(first) == right.at(row))
                    })
            })
            .map_or_else(EdgeRange::default, |group| group.rows.clone())
    }

    /// Sort order makes each range contiguous. Reuse the buckets across calls and store no edge cells.
    fn index_runs(&self, groups: &mut HashTable<EdgeRun>, ordered: &[RowNumber]) {
        let columns = self.partitions;
        let source = self.source;
        groups.clear();
        let mut at = 0;
        for run in ordered.chunk_by(|left, right| {
            source.at(*left) == source.at(*right)
                && columns
                    .iter()
                    .all(|&column| column.at(*left) == column.at(*right))
        }) {
            let Some(&first) = run.first() else { continue };
            let hash = vertex_hash(
                PartitionPrefix::from_iter(columns.iter().map(|column| column.at(first))),
                source.at(first),
            );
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

    /// Order a partition's outgoing edges by source and signed rank, rejecting ambiguous visits.
    fn sort_edges(
        &self,
        ordered: &mut Vec<RowNumber>,
        outgoing: &mut HashTable<EdgeRun>,
        count: RowCount,
    ) -> Result<(), OperatorFault> {
        let Self {
            partitions,
            source,
            rank,
            ..
        } = self;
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
        self.index_runs(outgoing, ordered);
        Ok(())
    }
}
/// Bind the corresponding root and edge partitions in the authored order.
fn bind_partitions(
    root_columns: &mut Vec<ColumnNumber>,
    edge_columns: &mut Vec<ColumnNumber>,
    arguments: &OrderedDfsArguments,
    root_shape: &Shape,
    edge_shape: &Shape,
) -> Result<(), OperatorFault> {
    root_columns.clear();
    edge_columns.clear();
    for name in &arguments.keys {
        root_columns.push(ColumnNumber::from(DeclaredFieldIndex::try_from((
            root_shape, name,
        ))?));
        edge_columns.push(ColumnNumber::from(DeclaredFieldIndex::try_from((
            edge_shape, name,
        ))?));
    }
    let root_number =
        ColumnNumber::from(DeclaredFieldIndex::try_from((root_shape, &arguments.root))?);
    root_columns.push(root_number);
    Ok(())
}
/// Resolve outgoing fields after the root prefix has been opened.
fn edge_fields(
    arguments: &OrderedDfsArguments,
    edge_shape: &Shape,
) -> Result<[ColumnNumber; 3], OperatorFault> {
    Ok([
        ColumnNumber::from(DeclaredFieldIndex::try_from((
            edge_shape,
            &arguments.source,
        ))?),
        ColumnNumber::from(DeclaredFieldIndex::try_from((
            edge_shape,
            &arguments.destination,
        ))?),
        ColumnNumber::from(DeclaredFieldIndex::try_from((edge_shape, &arguments.edge))?),
    ])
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
/// Traverse one physical reader pair using this worker's retained edge index.
pub(super) struct OrderedDfsKernelService<'a, I, S> {
    /// Recorder retained across the whole operation.
    kit: &'a I,
    /// Bound column operations and output writer.
    session: S,
    /// Worker storage reused between root sets.
    walk: &'a mut Walk,
}
impl<'a, I: Instruments, S> OrderedDfsKernelService<'a, I, S> {
    /// Keep the paired readers and reusable worker storage together.
    pub(super) const fn new(kit: &'a I, session: S, walk: &'a mut Walk) -> Self {
        Self { kit, session, walk }
    }
}
impl<'a, I: Instruments, S> OrderedDfsKernelServicePort<'a> for OrderedDfsKernelService<'a, I, S>
where
    S: ColumnsServicePort<'a, 0, Kit = I>,
    S::Writer: TableWrite,
{
    type Kit = I;
    fn recorder(&self) -> &'a I {
        self.kit
    }
    /// Visit roots and edges in the requested depth-first order.
    fn write_ordered_dfs(
        &mut self,
        arguments: &OrderedDfsArguments,
        root_shape: &Shape,
        edge_shape: &Shape,
    ) -> Result<(), OperatorFault> {
        self.kit.measure(
            concat!(module_path!(), stringify!(::write_ordered_dfs)).into(),
            || {
                let PairIo {
                    left: roots,
                    right: edges,
                    related: [],
                    writer: out,
                } = self.session.active_pair();
                let walk = &mut *self.walk;
                bind_partitions(
                    &mut walk.root_columns,
                    &mut walk.edge_columns,
                    arguments,
                    root_shape,
                    edge_shape,
                )?;
                let mut root_opened = OpenedColumns::default();
                let bound_roots = roots.bind_columns(&mut root_opened, &walk.root_columns);
                let Some((root, root_partitions)) = bound_roots.as_ref().split_last() else {
                    return Err(OperatorFault::ShapeMismatch);
                };
                let edge_outputs = edge_fields(arguments, edge_shape)?;
                let mut edge_opened = OpenedColumns::default();
                let [source, destination, edge] =
                    edge_outputs.map(|number| edges.open_column(&mut edge_opened, number));
                let order = edges.open_column(
                    &mut edge_opened,
                    ColumnNumber::from(DeclaredFieldIndex::try_from((
                        edge_shape,
                        &arguments.order,
                    ))?),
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
                let index = EdgeOrder {
                    roots: root_partitions,
                    partitions,
                    source,
                    rank: order,
                };
                index.sort_edges(&mut walk.ordered, &mut walk.outgoing, edges.rows())?;
                let kinds = &walk.output_kinds;
                walk.roots_seen.groups.clear();
                for row in RowNumbers::try_from(roots.rows())? {
                    let origin = root.at(row);
                    if RowNumber::from(PartitionRow(
                        &mut walk.roots_seen,
                        bound_roots.as_ref(),
                        row,
                    )) != row
                    {
                        continue;
                    }
                    let partition_hash =
                        PartitionPrefix::from_iter(root_partitions.iter().map(|key| key.at(row)));
                    let ordered = &walk.ordered;
                    let outgoing = &walk.outgoing;
                    let neighbors = |vertex| {
                        index.neighbors(outgoing, ordered, partition_hash.clone(), vertex, row)
                    };
                    walk.visited.clear();
                    let _: bool = walk.visited.insert(origin);
                    walk.stack.clear();
                    walk.stack.push(neighbors(origin));
                    let mut sequence = 0_u64;
                    while let Some(current) = next_edge(&mut walk.stack, &walk.ordered)? {
                        let next = destination.at(current);
                        let visit = EdgeVisit {
                            row,
                            roots: bound_roots.as_ref(),
                            source: source.at(current),
                            destination: next,
                            edge: edge.at(current),
                            sequence: CellWord::from(sequence),
                        };
                        out.project_row(visit.projection(kinds));
                        sequence += 1;
                        if walk.visited.insert(next) {
                            walk.stack.push(neighbors(next));
                        }
                    }
                }
                Ok(())
            },
        )
    }
}
