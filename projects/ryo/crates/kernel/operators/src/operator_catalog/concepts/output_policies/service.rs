//! Execute base, literal rows, and union output writes using the worker's selected recorder.
use super::interface::OutputPoliciesServicePort;
use crate::frame_owner::types::FrameLoan;
use crate::kernels::concepts::base_kernel::interface::BaseKernelServicePort;
use crate::kernels::concepts::rows_kernel::interface::RowsKernelServicePort;
use crate::kernels::concepts::union_kernel::interface::UnionKernelServicePort;
use crate::observation::interface::ObservationServicePort;
use crate::operator_catalog::collections::operators::union::types::{UnionColumns, UnionSource};
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::concepts::output_binding::interface::{
    BaseOutputServicePort, OutputBindingServicePort, RowsOutputServicePort, UnionOutputServicePort,
};
use crate::operator_catalog::concepts::paired_columns::schema::RowNumbers;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use crate::operator_catalog::concepts::row_write::schema::ProjectedRow;
use crate::operator_catalog::errors::OperatorFault;
use crate::run::concepts::writer_store::interface::WriterStoreServicePort as _;
use crate::run::types::{FileBuffers, NodeTable, Publication, TableHandle};
use crate::steps::types::SourceOrdinal;
use instrumentation::Instruments;
use ryo_symbols::lookup::types::TextId;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::types::{CellKind, Count, RowBuffer, RowCount};
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;
use std::cell::OnceCell;

/// Built-in base, literal rows, and union output policies bound to one worker recorder.
#[derive(Clone)]
pub(super) struct OutputPoliciesService<State>(State);

impl<I: Instruments> OutputPoliciesService<I> {
    /// Retain the worker recorder across base, literal rows, and union output writes.
    pub(super) const fn new(instruments: I) -> Self {
        Self(instruments)
    }
}

impl<I: Instruments> ObservationServicePort for OutputPoliciesService<I> {
    type Kit = I;

    fn operation_observer(&self) -> &I {
        &self.0
    }
}

impl<I: Instruments> OutputPoliciesServicePort for OutputPoliciesService<I> {
    fn observer(&self) -> &Self::Kit {
        &self.0
    }
}

impl<I: Instruments> OutputBindingServicePort for OutputPoliciesService<I> {
    type OutputPolicy = Self;

    fn output_policy(&self) -> &Self::OutputPolicy {
        self.0.measure_leaf(
            concat!(module_path!(), stringify!(::output_policy)).into(),
            || self,
        )
    }

    type Base = Self;
    type Rows = Self;
    type Union = Self;
}

impl<'a, P, D> From<(&'a P, D)> for OutputPoliciesService<(&'a P, D)> {
    fn from(state: (&'a P, D)) -> Self {
        Self(state)
    }
}

impl<'a, P, S, R> From<(&'a P, &'a mut S, &'a [R])>
    for OutputPoliciesService<(&'a P, &'a mut S, &'a [R])>
{
    fn from(state: (&'a P, &'a mut S, &'a [R])) -> Self {
        Self(state)
    }
}

impl<I: Instruments> BaseOutputServicePort<Self> for OutputPoliciesService<I> {
    type Writer<'a, S>
        = OutputPoliciesService<(&'a Self, FrameLoan<&'a mut FileBuffers<S>>)>
    where
        Self: 'a,
        S: WorkerTablesServicePort + 'a;
}

impl<I, S> BaseKernelServicePort
    for OutputPoliciesService<(&OutputPoliciesService<I>, FrameLoan<&mut FileBuffers<S>>)>
where
    I: Instruments,
    S: WorkerTablesServicePort,
{
    type Table = S::Table;

    fn finish_base(
        self,
        slot: OnceCell<S::Table>,
        rows: RowCount,
        mark: Count,
    ) -> Result<Publication<S::Table>, OperatorFault> {
        let Self((policy, FrameLoan(buffers))) = self;
        policy.0.measure(
            concat!(module_path!(), stringify!(::finish_base)).into(),
            || {
                let result = slot.into_inner().ok_or(OperatorFault::NotRun)?;
                Ok(Publication(
                    if buffers.scratch.temporaries.len() > usize::from(mark) {
                        drop(buffers.scratch.temporaries.pop());
                        buffers.store.publish_output(
                            crate::run::concepts::worker_output::types::WrittenTable::Materialized(
                                result,
                            ),
                        )
                    } else if usize::from(rows) == 0 {
                        NodeTable::Empty
                    } else {
                        NodeTable::Materialized(TableHandle::Lent(result))
                    },
                ))
            },
        )
    }
}

impl<I: Instruments> RowsOutputServicePort<Self> for OutputPoliciesService<I> {
    type Writer<'a, Writer>
        = OutputPoliciesService<(&'a Self, &'a mut Writer)>
    where
        Self: 'a,
        Writer: RowWriteServicePort + 'a;
}

impl<I, Writer> RowsKernelServicePort
    for OutputPoliciesService<(&OutputPoliciesService<I>, &mut Writer)>
where
    I: Instruments,
    Writer: RowWriteServicePort,
{
    fn write_rows(self, rows: &[Box<[TextId]>]) {
        let Self((policy, out)) = self;
        policy.0.measure(
            concat!(module_path!(), stringify!(::write_rows)).into(),
            || {
                for row in rows {
                    out.project_row(ProjectedRow {
                        kinds: row.iter().map(|_| CellKind::Symbol),
                        values: row.iter().map(|id| u64::from(u32::from(*id)).into()),
                    });
                }
            },
        );
    }
}

impl<I: Instruments> UnionOutputServicePort<Self> for OutputPoliciesService<I> {
    type Writer<'a, 'table, S>
        = OutputPoliciesService<(&'a Self, &'a mut S, &'a [UnionSource<S::Reader<'table>>])>
    where
        Self: 'a,
        'table: 'a,
        S: WorkerTablesServicePort + 'table;
}

impl<'table, I, S> UnionKernelServicePort
    for OutputPoliciesService<(
        &OutputPoliciesService<I>,
        &mut S,
        &[UnionSource<S::Reader<'table>>],
    )>
where
    I: Instruments,
    S: WorkerTablesServicePort + 'table,
{
    type Prepared = S::Prepared;
    type Table = S::Table;

    fn union(
        self,
        prepared: &S::Prepared,
        layout: UnionColumns<'_>,
        numbers: &mut RowBuffer,
    ) -> Result<S::Table, OperatorFault> {
        let Self((policy, store, sources)) = self;
        let (point, width_usize, column_mappings) = match layout {
            UnionColumns::Restricted(columns) => (
                concat!(module_path!(), stringify!(::union)),
                columns.len(),
                columns,
            ),
            UnionColumns::Authored { width, columns } => (
                concat!(module_path!(), stringify!(::union_many)),
                usize::from(width),
                columns,
            ),
        };
        policy.0.measure(point.into(), || {
            if let UnionColumns::Restricted(_) = layout {
                match sources {
                    [] | [_] => return Err(OperatorFault::MissingInput),
                    [left, right]
                        if usize::from(left.input) == 0 && usize::from(right.input) == 1 => {}
                    _ => return Err(OperatorFault::ShapeMismatch),
                }
            }
            let mapping_for = |ordinal: SourceOrdinal| {
                let Some(offset) = usize::from(ordinal).checked_sub(1) else {
                    return Ok(None);
                };
                let start = offset
                    .checked_mul(width_usize)
                    .ok_or(OperatorFault::ShapeMismatch)?;
                let end = start
                    .checked_add(width_usize)
                    .ok_or(OperatorFault::ShapeMismatch)?;
                column_mappings
                    .get(start..end)
                    .map(Some)
                    .ok_or(OperatorFault::ShapeMismatch)
            };
            let mut total = 0_usize;
            for source in sources {
                let available = usize::from(source.reader.width());
                let valid = match mapping_for(source.input)? {
                    None => available == width_usize,
                    Some(order) => order.iter().all(|&column| {
                        usize::try_from(u32::from(column)).is_ok_and(|index| index < available)
                    }),
                };
                if !valid {
                    return Err(OperatorFault::ShapeMismatch);
                }
                total = total
                    .checked_add(usize::from(source.reader.rows()))
                    .ok_or(OperatorFault::ShapeMismatch)?;
            }
            let mut writer = store.write(prepared, total.into());
            for source in sources {
                let reader = &source.reader;
                let reorder = mapping_for(source.input)?.filter(|order| {
                    order
                        .iter()
                        .copied()
                        .enumerate()
                        .any(|(index, column)| usize::try_from(u32::from(column)) != Ok(index))
                        || usize::from(reader.width()) != order.len()
                });
                if let Some(order) = reorder {
                    let rows = RowNumbers::try_from(reader.rows())?;
                    numbers.clear();
                    numbers.extend(rows);
                    RowWriteServicePort::gather(
                        &mut writer,
                        reader.gathered(numbers, order),
                        numbers.len().into(),
                    );
                } else {
                    RowWriteServicePort::append(&mut writer, reader.batches(), reader.rows());
                }
            }
            Ok(store.distinct(writer.finish()))
        })
    }
}
