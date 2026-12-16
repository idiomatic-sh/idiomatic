//! Validate transitions and propagate changed states from each partitioned root.
use super::interface::WorklistKernelServicePort;
use crate::operator_catalog::collections::operators::worklist::types::WorklistRows;
use crate::operator_catalog::concepts::columns::interface::{ColumnsServicePort, PairIo};
use crate::operator_catalog::concepts::columns::schema::DeclaredFieldIndex;
use crate::operator_catalog::concepts::columns::schema::RowNumbers;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort as _;
use crate::operator_catalog::concepts::row_write::schema::ProjectedRow;
use crate::operator_catalog::concepts::worklist_columns::interface::WorklistColumnsServicePort;
use crate::operator_catalog::concepts::worklist_columns::schema::WorklistColumns;
use crate::operator_catalog::concepts::worklist_lattice::interface::WorklistLatticeServicePort;
use crate::operator_catalog::concepts::worklist_traversal::interface::WorklistTraversalServicePort;
use crate::operator_catalog::concepts::worklist_traversal::schema::Scheduled;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::WorklistArguments;
use instrumentation::Instruments;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellKind, CellWord, ColumnName, RowCount, RowNumber};
use ryo_table::table_columns::interface::TableColumnsServicePort as TableColumns;
use ryo_table::table_write::interface::TableWriteServicePort;
use std::cmp::Ordering;

/// Bind partition column names once before reading any cells.
fn select_keys(
    target: &mut Vec<ColumnNumber>,
    shape: &Shape,
    names: &[ColumnName],
) -> Result<(), OperatorFault> {
    target.clear();
    for name in names {
        target.push(ColumnNumber::from(DeclaredFieldIndex::try_from((
            shape, name,
        ))?));
    }
    Ok(())
}

/// An empty lattice supports only an empty traversal.
fn empty_lattice(roots: RowCount, edges: RowCount) -> Result<(), OperatorFault> {
    if usize::from(roots) == 0 && usize::from(edges) == 0 {
        Ok(())
    } else {
        Err(OperatorFault::NotALattice)
    }
}

impl<R: TableColumns, E: TableColumns> WorklistColumns<'_, R, E> {
    /// Compare roots by partition and entity while leaving state out of the group key.
    fn compare_roots(&self, left: RowNumber, right: RowNumber) -> Ordering {
        let root_part = |row| {
            self.root_keys
                .as_ref()
                .iter()
                .map(move |cursor| cursor.at(row))
        };
        root_part(left)
            .cmp(root_part(right))
            .then_with(|| self.roots[0].at(left).cmp(&self.roots[0].at(right)))
    }
    /// Signed rank breaks ties only within the same partition, vertex and prior state.
    fn compare_edges(&self, left: RowNumber, right: RowNumber) -> Ordering {
        let edge_part = |row| {
            self.edge_keys
                .as_ref()
                .iter()
                .map(move |cursor| cursor.at(row))
        };
        let [source, _, before, _, rank] = &self.edges;
        edge_part(left)
            .cmp(edge_part(right))
            .then_with(|| source.at(left).cmp(&source.at(right)))
            .then_with(|| before.at(left).cmp(&before.at(right)))
            .then_with(|| {
                u64::from(rank.at(left))
                    .cast_signed()
                    .cmp(&u64::from(rank.at(right)).cast_signed())
            })
    }

    /// Only distinct ranks may exist within the same prior state.
    fn order_edges(&self, rows: &mut [RowNumber]) -> Result<(), OperatorFault> {
        rows.sort_unstable_by(|&left, &right| self.compare_edges(left, right));
        if rows
            .windows(2)
            .any(|pair| matches!(pair,[left,right] if self.compare_edges(*left,*right).is_eq()))
        {
            return Err(OperatorFault::DuplicateOrder);
        }
        Ok(())
    }
    /// Search the sorted edge range for the active state in this root partition.
    fn matching_edges<'a>(
        &'a self,
        edges: &'a [RowNumber],
        first: RowNumber,
        from: CellWord,
        active: CellWord,
    ) -> impl Iterator<Item = RowNumber> + 'a {
        let compare = move |row: RowNumber| {
            self.edge_keys
                .as_ref()
                .iter()
                .map(|cursor| cursor.at(row))
                .cmp(
                    self.root_keys
                        .as_ref()
                        .iter()
                        .map(|cursor| cursor.at(first)),
                )
                .then_with(|| self.edges[0].at(row).cmp(&from))
                .then_with(|| self.edges[2].at(row).cmp(&active))
        };
        let start = edges.partition_point(|&row| compare(row).is_lt());
        edges
            .get(start..)
            .unwrap_or_default()
            .iter()
            .copied()
            .take_while(move |&row| compare(row).is_eq())
    }
    /// Read partition cells directly from the root followed by the computed transition.
    fn value(&self, first: RowNumber, suffix: &[CellWord; 6], column: ColumnNumber) -> CellWord {
        let slot = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        let keys = self.root_keys.as_ref();
        if let Some(cursor) = keys.get(slot) {
            return cursor.at(first);
        }
        suffix.get(slot - keys.len()).copied().unwrap_or(suffix[5])
    }
    /// Render the six transition fields using the original vertex and state kinds.
    fn kind(&self, kinds: &[CellKind], column: ColumnNumber) -> CellKind {
        let slot = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        if let Some(&kind) = kinds.get(slot) {
            return kind;
        }
        match slot - kinds.len() {
            0..=2 => self.kinds[0],
            3 => CellKind::Number,
            _ => self.kinds[1],
        }
    }
}

/// Borrowed execution state for the current step.
pub(super) struct WorklistKernelService<'a, I, C, L, F> {
    /// The observer retained by the selected column session.
    kit: &'a I,
    /// Reader pair and output writer.
    columns: C,
    /// Order and spelling resolution for this run.
    lattice: L,
    /// Scheduling and state transitions chosen for this run.
    traversal: F,
    /// Reusable sorted row indices.
    rows: &'a mut WorklistRows,
}
impl<'a, I: Instruments, C, L, F> WorklistKernelService<'a, I, C, L, F> {
    /// Keep all reusable dependencies out of the execution request.
    pub(super) const fn new(
        kit: &'a I,
        columns: C,
        lattice: L,
        traversal: F,
        rows: &'a mut WorklistRows,
    ) -> Self {
        Self {
            kit,
            columns,
            lattice,
            traversal,
            rows,
        }
    }
}

impl<'a, I, C, L, F> WorklistKernelServicePort<'a> for WorklistKernelService<'a, I, C, L, F>
where
    I: Instruments,
    C: WorklistColumnsServicePort<'a>,
    C::Pair: ColumnsServicePort<'a, 0, Writer: TableWriteServicePort>,
    L: WorklistLatticeServicePort,
    F: WorklistTraversalServicePort,
{
    type Kit = I;
    fn recorder(&self) -> &'a I {
        self.kit
    }
    fn write_worklist(
        &mut self,
        arguments: &WorklistArguments,
        root_shape: &Shape,
        edge_shape: &Shape,
        lattice_shape: &Shape,
    ) -> Result<(), OperatorFault> {
        self.kit.measure_result(
            concat!(module_path!(), stringify!(::write_worklist)).into(),
            || {
                let scratch = &mut *self.rows;
                let lattice = &mut self.lattice;
                let Some(bottom) = lattice.read_lattice(
                    ColumnNumber::from(DeclaredFieldIndex::try_from((
                        lattice_shape,
                        &arguments.lower,
                    ))?),
                    ColumnNumber::from(DeclaredFieldIndex::try_from((
                        lattice_shape,
                        &arguments.upper,
                    ))?),
                )?
                else {
                    let pair = self.columns.pair().active_pair();
                    return empty_lattice(pair.left.rows(), pair.right.rows());
                };
                select_keys(&mut scratch.root_keys, root_shape, &arguments.root_keys)?;
                select_keys(&mut scratch.edge_keys, edge_shape, &arguments.edge_keys)?;
                let fields = self.columns.bind_worklist(
                    arguments,
                    root_shape,
                    edge_shape,
                    &scratch.root_keys,
                    &scratch.edge_keys,
                )?;
                let PairIo {
                    left: roots,
                    right: edges,
                    related: [],
                    writer: output,
                } = self.columns.pair().active_pair();
                scratch.root_kinds.clear();
                scratch
                    .root_kinds
                    .extend(scratch.root_keys.iter().map(|&column| roots.kind(column)));
                let [entity, initial] = fields.roots;
                let [_, target, before, after, rank] = fields.edges;
                scratch.edges.clear();
                for row in RowNumbers::try_from(edges.rows())? {
                    let _after_state = lattice.state_id(after.at(row))?;
                    let _before_state = lattice.state_id(before.at(row))?;
                    scratch.edges.push(row);
                }
                fields.order_edges(&mut scratch.edges)?;
                let compare_roots =
                    |&left: &RowNumber, &right: &RowNumber| fields.compare_roots(left, right);
                scratch.roots.clear();
                scratch.roots.extend(RowNumbers::try_from(roots.rows())?);
                scratch.roots.sort_unstable_by(compare_roots);
                let groups = scratch
                    .roots
                    .chunk_by(|left, right| compare_roots(left, right).is_eq());
                for group in groups {
                    let Some(&first) = group.first() else {
                        continue;
                    };
                    let origin = entity.at(first);
                    let root_state = group.iter().try_fold(bottom, |previous, &row| {
                        lattice.join_states(previous, lattice.state_id(initial.at(row))?)
                    })?;
                    self.traversal.start(first, origin, root_state);
                    while let Some(scheduled) = self.traversal.next() {
                        let from = match scheduled {
                            Scheduled::Root(row) => entity.at(row),
                            Scheduled::Target(row) => target.at(row),
                        };
                        let active = lattice.state_word(
                            self.traversal
                                .state(from)
                                .ok_or(OperatorFault::NotALattice)?,
                        )?;
                        for edge in fields.matching_edges(&scratch.edges, first, from, active) {
                            let to = target.at(edge);

                            let held = self.traversal.state(to).unwrap_or(bottom);
                            let joined =
                                lattice.join_states(held, lattice.state_id(after.at(edge))?)?;
                            if let Some(reached) = self.traversal.reach(edge, to, bottom, joined) {
                                let reached_word = lattice.state_word(reached)?;
                                let suffix =
                                    [origin, from, to, rank.at(edge), active, reached_word];
                                let columns = (0..fields.root_keys.as_ref().len() + suffix.len())
                                    .map(|i| {
                                        ColumnNumber::from(u32::try_from(i).unwrap_or(u32::MAX))
                                    });
                                output.project_row(ProjectedRow {
                                    kinds: columns
                                        .clone()
                                        .map(|column| fields.kind(&scratch.root_kinds, column)),
                                    values: columns
                                        .map(|column| fields.value(first, &suffix, column)),
                                });
                            }
                        }
                    }
                }
                Ok(())
            },
        )
    }
}
