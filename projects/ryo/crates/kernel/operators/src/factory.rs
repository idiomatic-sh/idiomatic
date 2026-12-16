//! Forward the caller-selected components to the worker.
use crate::compare::concepts::evaluation_binding::interface::EvaluationBindingServicePort;
use crate::compare::concepts::expression_binding::interface::ExpressionBindingServicePort;
use crate::compare::concepts::scalar_bindings::interface::ScalarBindingsServicePort;
use crate::compare::concepts::scalar_evaluation::interface::ScalarEvaluationServicePort;
use crate::compare::concepts::scalar_selection::interface::ScalarSelectionServicePort;
use crate::compare::concepts::scalar_words::interface::ScalarWordsServicePort;
use crate::compare::schema::ScalarCell;
use crate::compare::types::Scalar;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::concepts::band::interface::BandServicePort;
use crate::kernels::concepts::band::schema::PairContext;
use crate::kernels::concepts::band_binding::interface::BandBindingServicePort;
use crate::kernels::concepts::projection_writer::interface::ProjectionWriterServicePort;
use crate::kernels::concepts::selection_binding::interface::SelectionBindingServicePort;
use crate::kernels::concepts::selection_scan::interface::SelectionScanServicePort;
use crate::kernels::schema::SelectScratch;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::prefix::interface::PrefixServicePort;
use crate::snapshot::interface::SnapshotServicePort;
use crate::worker::interface::WorkerServicePort;
use instrumentation::Instruments;
use ryo_table::table::types::RowNumber;
use ryo_table::table_read::interface::TableReadServicePort as TableRead;

/// Forward both lazy constructors. The worker passes its recorder to the selected constructor.
///
/// ```compile_fail,E0061
/// let _ = ryo_operators::factory::new(instrumentation::Off);
/// ```
#[must_use = "select the worker operation"]
pub fn new<I, C, P, S, F>(recorder: I, codec: C, prefix: P) -> impl WorkerServicePort
where
    I: Instruments,
    C: FnOnce(I) -> S,
    P: FnOnce(I) -> F,
    S: SnapshotServicePort + Clone + Send + Sync,
    F: PrefixServicePort,
{
    crate::worker::factory::new(recorder, codec, prefix)
}

impl<Owner> EvaluationBindingServicePort for Owner
where
    Owner: ScalarBindingsServicePort + ObservationServicePort + ExpressionBindingServicePort,
    Owner::Selection: ScalarSelectionServicePort,
{
    fn evaluation<'a>(
        &'a self,
        words: &'a mut impl ScalarWordsServicePort,
    ) -> impl ScalarEvaluationServicePort + 'a {
        crate::compare::concepts::scalar_evaluation::factory::new(
            self.operation_observer(),
            self.selected_functions(),
            self,
            words,
        )
    }
}

impl<Owner: ObservationServicePort> BandBindingServicePort for Owner {
    fn band<'scan, 'cols, S, E, F>(
        &'scan self,
        inputs: Option<[&'scan S; 2]>,
        ctx: PairContext<'scan, S::Cursor<'cols>>,
        eval: E,
        emit: F,
    ) -> impl BandServicePort + 'scan
    where
        'cols: 'scan,
        S: TableRead + 'cols,
        E: FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault> + 'scan,
        F: FnMut([RowNumber; 2], &mut E) -> Result<(), OperatorFault> + 'scan,
    {
        crate::kernels::concepts::band::factory::new(
            self.operation_observer(),
            inputs,
            ctx,
            eval,
            emit,
        )
    }
}

impl<Owner: ObservationServicePort + EvaluationBindingServicePort> SelectionBindingServicePort
    for Owner
{
    fn selection<'scan, S, W, R>(
        &'scan self,
        inputs: &'scan [S],
        resources: &'scan mut R,
        writer: &'scan mut W,
        scratch: SelectScratch<'scan>,
    ) -> impl SelectionScanServicePort<'scan> + 'scan
    where
        S: TableRead,
        W: ProjectionWriterServicePort,
        R: FileResourcesServicePort,
    {
        crate::kernels::concepts::selection_scan::factory::new(
            self, inputs, resources, writer, scratch,
        )
    }
}
