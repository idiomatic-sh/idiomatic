//! Bind the physical output operations to the recorder selected for this worker.
use super::interface::OutputBindingServicePort;
use crate::operator_catalog::collections::operators::base::types::BaseWriter;
use crate::operator_catalog::collections::operators::rows::types::RowsWriter;
use crate::operator_catalog::collections::operators::union::types::UnionWriter;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use instrumentation::Instruments;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Default output operations selected once at the composition root.
#[derive(Clone)]
pub(super) struct OutputBindingService<I> {
    /// Shared by the table, literal and union writers.
    instruments: I,
}

impl<I: Instruments> OutputBindingService<I> {
    /// Retain the caller's observer without constructing another recorder.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> ObservationServicePort for OutputBindingService<I> {
    type Kit = I;
    fn operation_observer(&self) -> &I {
        &self.instruments
    }
}

impl<I: Instruments> OutputBindingServicePort for OutputBindingService<I> {
    type OutputPolicy = Self;
    fn output_policy(&self) -> &Self {
        self.instruments.measure_leaf(
            concat!(module_path!(), stringify!(::output_policy)).into(),
            || self,
        )
    }
    type Base<'a, S>
        = BaseWriter<'a, Self, S>
    where
        Self: 'a,
        S: Tables + 'a;
    type Rows<'a, Writer>
        = RowsWriter<'a, Self, Writer>
    where
        Self: 'a,
        Writer: RowWriteServicePort + 'a;
    type Union<'a, 'table, S>
        = UnionWriter<'a, 'table, Self, S>
    where
        Self: 'a,
        'table: 'a,
        S: Tables + 'table;
}
