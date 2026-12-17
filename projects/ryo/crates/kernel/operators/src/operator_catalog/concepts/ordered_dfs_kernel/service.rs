//! Catalog and execution behavior for the ordered-dfs operator.
use super::interface::OrderedDfsKernelServicePort;
use super::interface::OrderedDfsKernelSessionServicePort;
use super::schema::{EdgeOrder, EdgeVisit};
use crate::kernels::concepts::partitions::schema::{PartitionPrefix, PartitionRow};
use crate::kernels::concepts::traversal_binding::types::OrderedLoan;
use crate::operator_catalog::collections::operators::ordered_dfs::types::{
    EdgeRange, EdgeRun, VertexHash,
};
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::concepts::paired_columns::interface::PairedColumnsServicePort;
use crate::operator_catalog::concepts::paired_columns::schema::DeclaredFieldIndex;
use crate::operator_catalog::concepts::paired_columns::schema::RowNumbers;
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
/// Retained traversal policy or a session borrowing that policy.
#[derive(Clone)]
pub(super) struct OrderedDfsKernelService<State>(State);

impl<I: Instruments> OrderedDfsKernelService<I> {
    /// Store the selected recorder for all traversals by this worker.
    pub(super) const fn new(instruments: I) -> Self {
        Self(instruments)
    }
}

impl<I: Instruments> OrderedDfsKernelServicePort for OrderedDfsKernelService<I> {
    type Kit = I;
    fn observer(&self) -> &I {
        &self.0
    }
    type Session<'a, C>
        = OrderedDfsKernelService<OrderedScan<'a, I, C>>
    where
        Self: 'a,
        C: PairedColumnsServicePort<'a, 0, Writer: TableWrite> + 'a;
}

/// Exclusive access to one ordered traversal.
pub(super) struct OrderedScan<'a, I, C> {
    /// The recorder selected for traversal, independently of paired reads.
    kit: &'a I,
    /// Reader pair, writer and frontier with matching lifetimes.
    loan: OrderedLoan<'a, C>,
}

impl<'a, I: Instruments, C, P: OrderedDfsKernelServicePort<Kit = I>>
    From<(&'a P, OrderedLoan<'a, C>)> for OrderedDfsKernelService<OrderedScan<'a, I, C>>
{
    fn from((worker, loan): (&'a P, OrderedLoan<'a, C>)) -> Self {
        Self(OrderedScan {
            kit: worker.observer(),
            loan,
        })
    }
}

/// Pack fixed edge columns and optional partition columns into a stack buffer when small.
fn pack_edge_columns<'a>(
    inline: &'a mut [ColumnNumber; 16],
    overflow: &'a mut Vec<ColumnNumber>,
    edge_outputs: [ColumnNumber; 3],
    order_col: ColumnNumber,
    partitions: &[ColumnNumber],
) -> &'a [ColumnNumber] {
    let total = 4 + partitions.len();
    if let Some(prefix) = inline.get_mut(..total) {
        if let Some(head) = prefix.get_mut(..3) {
            head.copy_from_slice(&edge_outputs);
        }
        if let Some(tail) = prefix.get_mut(4..) {
            tail.copy_from_slice(partitions);
        }
        prefix
    } else {
        overflow.reserve_exact(total);
        overflow.extend_from_slice(&edge_outputs);
        overflow.push(order_col);
        overflow.extend_from_slice(partitions);
        overflow.as_slice()
    }
}

impl<'a, I: Instruments, C> OrderedDfsKernelSessionServicePort<'a>
    for OrderedDfsKernelService<OrderedScan<'a, I, C>>
where
    C: PairedColumnsServicePort<'a, 0, Writer: TableWrite>,
{
    type Kit = I;
    fn recorder(&self) -> &'a I {
        self.0.kit
    }
    /// Visit roots and edges in the requested depth-first order.
    fn write_ordered_dfs(
        &mut self,
        arguments: &OrderedDfsArguments,
        root_shape: &Shape,
        edge_shape: &Shape,
    ) -> Result<(), OperatorFault> {
        self.0.kit.measure(
            concat!(module_path!(), stringify!(::write_ordered_dfs)).into(),
            || {
                let (roots, edges, [], out) = self.0.loan.columns.active_pair();
                let walk = &mut *self.0.loan.walk;
                bind_partitions(
                    &mut walk.root_columns,
                    &mut walk.edge_columns,
                    arguments,
                    root_shape,
                    edge_shape,
                )?;
                let bound_roots = roots.bind_columns(&walk.root_columns);
                let Some((root, root_partitions)) = bound_roots.as_ref().split_last() else {
                    return Err(OperatorFault::ShapeMismatch);
                };
                let edge_outputs = edge_fields(arguments, edge_shape)?;
                let order_col = ColumnNumber::from(DeclaredFieldIndex::try_from((
                    edge_shape,
                    &arguments.order,
                ))?);
                let mut inline = [order_col; 16];
                let mut overflow = Vec::new();
                let edge_all = pack_edge_columns(
                    &mut inline,
                    &mut overflow,
                    edge_outputs,
                    order_col,
                    &walk.edge_columns,
                );
                let bound_edges = edges.bind_columns(edge_all);
                let [source, destination, edge, order, partitions @ ..] = bound_edges.as_ref()
                else {
                    return Err(OperatorFault::ShapeMismatch);
                };
                let (source, destination, edge, order) = (*source, *destination, *edge, *order);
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
                        out.project_row(ProjectedRow::from((&visit, kinds.as_slice())));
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
