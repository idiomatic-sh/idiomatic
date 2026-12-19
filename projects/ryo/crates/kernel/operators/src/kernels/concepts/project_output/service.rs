//! Emit distinct projected rows using the worker's selected recorder.
use super::interface::ProjectOutputServicePort;
use crate::kernels::concepts::group_worker::interface::GroupWorkerServicePort;
use crate::kernels::concepts::project_kernel::interface::ProjectKernelServicePort;
use crate::kernels::concepts::unary_binding::interface::ProjectionOutput;
use crate::observation::interface::ObservationServicePort;
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::concepts::paired_columns::schema::RowNumbers;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::run::concepts::group_keys::interface::GroupKeysServicePort as _;
use crate::run::concepts::row_groups::interface::RowGroupsServicePort;
use crate::run::concepts::row_groups::schema::DistinctRows;
use instrumentation::Instruments;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::RowNumber;
use ryo_table::table_columns::interface::TableColumnsServicePort;

/// Built-in projection policy retaining the worker recorder or active projection loan.
#[derive(Clone)]
pub(super) struct ProjectOutputService<I, State = ()> {
    /// Recorder retained for distinct projection writes.
    instruments: I,
    /// Borrowed worker, source, writer, and scratch during an active projection.
    state: State,
}

impl<I: Instruments> ProjectOutputService<I> {
    /// Retain the worker recorder across distinct projection writes.
    pub(super) const fn new(instruments: I) -> Self {
        Self {
            instruments,
            state: (),
        }
    }
}

impl<I: Instruments> ProjectOutputServicePort for ProjectOutputService<I> {
    type Kit = I;

    fn observer(&self) -> &Self::Kit {
        &self.instruments
    }
}

impl<I: Instruments> ProjectionOutput for ProjectOutputService<I> {
    type Writer<'a, Worker, Source, Writer>
        = ProjectOutputService<
        &'a I,
        (
            &'a Worker,
            &'a Source,
            &'a mut Writer,
            &'a mut DistinctRows,
            &'a mut Vec<RowNumber>,
        ),
    >
    where
        Self: 'a,
        Worker: GroupWorkerServicePort<Groups: AsRef<Self>> + ObservationServicePort + 'a,
        Source: TableColumnsServicePort + 'a,
        Writer: RowWriteServicePort + 'a;
}

impl<'a, I, Worker, Source, Writer>
    From<(
        &'a Worker,
        &'a Source,
        &'a mut Writer,
        &'a mut DistinctRows,
        &'a mut Vec<RowNumber>,
    )>
    for ProjectOutputService<
        &'a I,
        (
            &'a Worker,
            &'a Source,
            &'a mut Writer,
            &'a mut DistinctRows,
            &'a mut Vec<RowNumber>,
        ),
    >
where
    I: Instruments,
    Worker: GroupWorkerServicePort<Groups: AsRef<ProjectOutputService<I>>> + ObservationServicePort,
    Source: TableColumnsServicePort,
    Writer: RowWriteServicePort,
{
    fn from(
        state: (
            &'a Worker,
            &'a Source,
            &'a mut Writer,
            &'a mut DistinctRows,
            &'a mut Vec<RowNumber>,
        ),
    ) -> Self {
        let instruments = &state.0.row_groups().as_ref().instruments;
        Self { instruments, state }
    }
}

impl<I, Owner, Source, Writer> ProjectKernelServicePort
    for ProjectOutputService<
        &I,
        (
            &Owner,
            &Source,
            &mut Writer,
            &mut DistinctRows,
            &mut Vec<RowNumber>,
        ),
    >
where
    I: Instruments,
    Owner: ObservationServicePort + GroupWorkerServicePort,
    Source: TableColumnsServicePort,
    Writer: RowWriteServicePort,
{
    fn project_distinct(self, selected: &[ColumnNumber]) -> Result<(), OperatorFault> {
        let Self {
            instruments,
            state: (owner, source, writer, seen, kept),
        } = self;
        instruments.measure(
            concat!(module_path!(), stringify!(::project)).into(),
            || {
                let rows = <Owner::Groups as RowGroupsServicePort>::Keys::from((
                    owner.row_groups(),
                    &source.cursors(selected),
                ))
                .first_rows(seen, RowNumbers::try_from(source.rows())?, kept);
                writer.gather(source.gathered(rows, selected), rows.len().into());
                Ok(())
            },
        )
    }
}
