//! Validate transitions and propagate changed states from each partitioned root.
use super::interface::WorklistKernelServicePort;
use super::interface::WorklistKernelSessionServicePort;
use crate::kernels::concepts::traversal_binding::types::QueueLoan;
use crate::operator_catalog::collections::operators::worklist::types::WorklistRows;
use crate::operator_catalog::concepts::paired_columns::interface::{
    PairIo, PairedColumnsServicePort,
};
use crate::operator_catalog::concepts::paired_columns::schema::DeclaredFieldIndex;
use crate::operator_catalog::concepts::paired_columns::schema::RowNumbers;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort as _;
use crate::operator_catalog::concepts::row_write::schema::ProjectedRow;
use crate::operator_catalog::concepts::worklist_columns::interface::WorklistColumnsServicePort;
use crate::operator_catalog::concepts::worklist_columns::interface::WorklistColumnsSessionServicePort;
use crate::operator_catalog::concepts::worklist_columns::schema::WorklistColumns;
use crate::operator_catalog::concepts::worklist_lattice::interface::WorklistLatticeServicePort;
use crate::operator_catalog::concepts::worklist_lattice::interface::WorklistLatticeSessionServicePort;
use crate::operator_catalog::concepts::worklist_lattice::schema::LatticeOrder;
use crate::operator_catalog::concepts::worklist_traversal::interface::WorklistTraversalServicePort;
use crate::operator_catalog::concepts::worklist_traversal::interface::WorklistTraversalSessionServicePort;
use crate::operator_catalog::concepts::worklist_traversal::schema::Scheduled;
use crate::operator_catalog::concepts::worklist_traversal::schema::{Emission, HeldState};
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::WorklistArguments;
use instrumentation::Instruments;
use ryo_table::column_read::interface::ColumnReadServicePort as ColumnRead;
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

impl<R: ColumnRead, E: ColumnRead, RK: AsRef<[R]>, EK: AsRef<[E]>> WorklistColumns<R, E, RK, EK> {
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
    /// Keep states for each partition and vertex together.
    fn group_roots<'a>(
        &'a self,
        rows: &'a mut Vec<RowNumber>,
        count: RowCount,
    ) -> Result<impl Iterator<Item = &'a [RowNumber]>, OperatorFault> {
        rows.clear();
        rows.extend(RowNumbers::try_from(count)?);
        rows.sort_unstable_by(|&left, &right| self.compare_roots(left, right));
        Ok(rows.chunk_by(|&left, &right| self.compare_roots(left, right).is_eq()))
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
}

/// Retain the selected worker policies and lend them the physical inputs per scan.
#[derive(Clone)]
pub(super) struct WorklistKernelService<P, R> {
    /// Worker choices or their active scan sessions.
    policy: P,
    /// Reusable sorted row indices while a scan is active.
    rows: R,
}

/// Bind each propagation stage once and open its session on the same queue loan.
#[derive(Clone)]
pub(super) struct WorklistPolicies<I, C, L, F> {
    /// Observer for complete kernel dispatch.
    kit: I,
    /// Root and edge projection.
    columns: C,
    /// State validation and join strategy.
    lattice: L,
    /// Propagation strategy.
    traversal: F,
}
impl<
    I: Instruments,
    B: WorklistColumnsServicePort,
    L: WorklistLatticeServicePort,
    F: WorklistTraversalServicePort,
> WorklistKernelService<WorklistPolicies<I, B, L, F>, ()>
{
    /// Select the worker's algorithms before opening any inputs.
    pub(super) const fn new(kit: I, columns: B, lattice: L, traversal: F) -> Self {
        Self {
            policy: WorklistPolicies {
                kit,
                columns,
                lattice,
                traversal,
            },
            rows: (),
        }
    }
}
impl<
    I: Instruments,
    B: WorklistColumnsServicePort,
    L: WorklistLatticeServicePort,
    F: WorklistTraversalServicePort,
> WorklistKernelServicePort for WorklistKernelService<WorklistPolicies<I, B, L, F>, ()>
{
    type Policy = WorklistPolicies<I, B, L, F>;
    fn propagation_policy(&self) -> &Self::Policy {
        &self.policy
    }
    type Session<'a, C, K>
        = WorklistKernelService<
        WorklistPolicies<&'a I, B::Session<'a, C>, L::Session<'a, K>, F::Session<'a>>,
        &'a mut WorklistRows,
    >
    where
        Self: 'a,
        C: PairedColumnsServicePort<'a, 0, Writer: TableWriteServicePort> + 'a,
        K: TableColumns + 'a;
}
impl<'a, I: Instruments, B, L, F, C, K>
    From<(&'a WorklistPolicies<I, B, L, F>, QueueLoan<'a, C, K>)>
    for WorklistKernelService<
        WorklistPolicies<&'a I, B::Session<'a, C>, L::Session<'a, K>, F::Session<'a>>,
        &'a mut WorklistRows,
    >
where
    B: WorklistColumnsServicePort,
    L: WorklistLatticeServicePort,
    F: WorklistTraversalServicePort,
    C: PairedColumnsServicePort<'a, 0, Writer: TableWriteServicePort> + 'a,
    K: TableColumns + 'a,
{
    fn from(
        (
            worker,
            QueueLoan {
                columns,
                lattice,
                queue,
            },
        ): (&'a WorklistPolicies<I, B, L, F>, QueueLoan<'a, C, K>),
    ) -> Self {
        Self {
            policy: WorklistPolicies {
                kit: &worker.kit,
                columns: B::Session::from((worker.columns.columns_policy(), columns)),
                lattice: L::Session::from((
                    worker.lattice.lattice_policy(),
                    lattice,
                    &mut queue.lattice,
                )),
                traversal: F::Session::from((
                    worker.traversal.traversal_policy(),
                    &mut queue.traversal,
                )),
            },
            rows: &mut queue.walk,
        }
    }
}
impl<'a, I, C, L, F> WorklistKernelSessionServicePort<'a>
    for WorklistKernelService<WorklistPolicies<&'a I, C, L, F>, &'a mut WorklistRows>
where
    I: Instruments,
    C: WorklistColumnsSessionServicePort<'a>,
    C::Pair: PairedColumnsServicePort<'a, 0, Writer: TableWriteServicePort>,
    L: WorklistLatticeSessionServicePort,
    F: WorklistTraversalSessionServicePort,
{
    type Kit = I;
    fn recorder(&self) -> &'a I {
        self.policy.kit
    }
    fn write_worklist(
        &mut self,
        arguments: &WorklistArguments,
        root_shape: &Shape,
        edge_shape: &Shape,
        lattice_shape: &Shape,
    ) -> Result<(), OperatorFault> {
        self.policy.kit.measure_result(
            concat!(module_path!(), stringify!(::write_worklist)).into(),
            || {
                let scratch = &mut *self.rows;
                let lattice = &mut self.policy.lattice;
                let lower = DeclaredFieldIndex::try_from((lattice_shape, &arguments.lower))?;
                let upper = DeclaredFieldIndex::try_from((lattice_shape, &arguments.upper))?;
                let LatticeOrder::Bottom(bottom) =
                    lattice.read_lattice(lower.into(), upper.into())?
                else {
                    let pair = self.policy.columns.pair().active_pair();
                    return empty_lattice(pair.left.rows(), pair.right.rows());
                };
                select_keys(&mut scratch.root_keys, root_shape, &arguments.root_keys)?;
                select_keys(&mut scratch.edge_keys, edge_shape, &arguments.edge_keys)?;
                let fields = self.policy.columns.bind_worklist(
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
                } = self.policy.columns.pair().active_pair();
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
                let groups = fields.group_roots(&mut scratch.roots, roots.rows())?;
                for group in groups {
                    let Some(&first) = group.first() else {
                        continue;
                    };
                    let origin = entity.at(first);
                    let root_state = group.iter().try_fold(bottom, |previous, &row| {
                        lattice.join_states(previous, lattice.state_id(initial.at(row))?)
                    })?;
                    self.policy.traversal.start(first, origin, root_state);
                    loop {
                        let from = match self.policy.traversal.next() {
                            Scheduled::Complete => break,
                            Scheduled::Root(row) => entity.at(row),
                            Scheduled::Target(row) => target.at(row),
                        };
                        let HeldState::Known(current) = self.policy.traversal.state(from) else {
                            return Err(OperatorFault::NotALattice);
                        };
                        let active = lattice.state_word(current)?;
                        for edge in fields.matching_edges(&scratch.edges, first, from, active) {
                            let to = target.at(edge);

                            let held = match self.policy.traversal.state(to) {
                                HeldState::Unvisited => bottom,
                                HeldState::Known(previous) => previous,
                            };
                            let joined =
                                lattice.join_states(held, lattice.state_id(after.at(edge))?)?;
                            if let Emission::Emit(reached) = self
                                .policy
                                .traversal
                                .record_transition(edge, to, bottom, joined)
                            {
                                let reached_word = lattice.state_word(reached)?;
                                let prefix = ProjectedRow {
                                    kinds: scratch.root_kinds.iter().copied(),
                                    values: fields
                                        .root_keys
                                        .as_ref()
                                        .iter()
                                        .map(|key| key.at(first)),
                                };
                                let [vertex, state] = fields.kinds;
                                let transition = ProjectedRow {
                                    kinds: [vertex, vertex, vertex, CellKind::Number, state, state]
                                        .into_iter(),
                                    values: [origin, from, to, rank.at(edge), active, reached_word]
                                        .into_iter(),
                                };
                                output.project_row(ProjectedRow::from((prefix, transition)));
                            }
                        }
                    }
                }
                Ok(())
            },
        )
    }
}
