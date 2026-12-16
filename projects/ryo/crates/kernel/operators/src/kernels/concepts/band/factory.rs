//! Bind the recorder, both readers and their projection callbacks for one scan.
use super::interface::BandPathsServicePort;
use super::service::{BandPathsService, BandService};
use crate::compare::schema::ScalarCell;
use crate::compare::types::Scalar;
use crate::kernels::concepts::band::interface::BandServicePort;
use crate::kernels::concepts::band::schema::PairContext;
use crate::kernels::concepts::band_binding::interface::BandBindingServicePort;
use crate::operator_catalog::errors::OperatorFault;
use instrumentation::Instruments;
use ryo_table::table::types::RowNumber;
use ryo_table::table_read::interface::TableReadServicePort as TableRead;

/// Install sorted-band dispatch and the worker's observer.
pub fn new<I>(kit: I) -> impl BandBindingServicePort + Clone + Send + Sync
where
    I: Instruments,
{
    BandFactory { kit }
}

/// Recorded pair dispatch selected at worker construction.
#[derive(Clone)]
struct BandFactory<I> {
    /// Recorder shared across bound reader pairs.
    kit: I,
}

impl<I: Instruments> BandBindingServicePort for BandFactory<I> {
    fn bind<'scan, P>(&'scan self, paths: P) -> impl BandServicePort + 'scan
    where
        P: BandPathsServicePort + 'scan,
    {
        BandService::new(&self.kit, paths)
    }
}

/// Retain the opened columns used by both the evaluator and the output sink.
pub(crate) fn paths<'scan, 'cols, S, E, F>(
    inputs: Option<[&'scan S; 2]>,
    ctx: PairContext<'scan, S::Cursor<'cols>>,
    eval: E,
    emit: F,
) -> impl BandPathsServicePort + 'scan
where
    'cols: 'scan,
    S: TableRead + 'cols,
    E: FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault> + 'scan,
    F: FnMut([RowNumber; 2], &mut E) -> Result<(), OperatorFault> + 'scan,
{
    BandPathsService::new(inputs, ctx, eval, emit)
}
