//! Bind the recorder, both readers and their projection callbacks for one scan.
use super::service::BandService;
use crate::compare::schema::ScalarCell;
use crate::compare::types::Scalar;
use crate::kernels::concepts::band::interface::BandServicePort;
use crate::kernels::concepts::band::schema::PairContext;
use crate::operator_catalog::errors::OperatorFault;
use instrumentation::Instruments;
use ryo_table::table::types::RowNumber;
use ryo_table::table_read::interface::TableReadServicePort as TableRead;

/// Retain the opened columns used by both the evaluator and the output sink.
pub(crate) fn new<'scan, 'cols, I, S, E, F>(
    kit: &'scan I,
    inputs: Option<[&'scan S; 2]>,
    ctx: PairContext<'scan, S::Cursor<'cols>>,
    eval: E,
    emit: F,
) -> impl BandServicePort + 'scan
where
    I: Instruments,
    'cols: 'scan,
    S: TableRead + 'cols,
    E: FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault> + 'scan,
    F: FnMut([RowNumber; 2], &mut E) -> Result<(), OperatorFault> + 'scan,
{
    BandService::new(kit, inputs, ctx, eval, emit)
}
