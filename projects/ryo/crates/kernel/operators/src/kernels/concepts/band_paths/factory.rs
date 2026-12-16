//! Bind the recorder, both readers and their projection callbacks for one scan.
use crate::compare::schema::ScalarCell;
use crate::compare::types::Scalar;
use crate::kernels::concepts::band::schema::PairContext;
use crate::operator_catalog::errors::OperatorFault;
use instrumentation::Instruments;
use ryo_table::table::types::RowNumber;
use ryo_table::table_read::interface::TableReadServicePort as TableRead;

use super::interface::BandPathsServicePort;
use super::service::BandPathsService;
use crate::kernels::concepts::flat_eval::interface::FlatEvalServicePort;

/// Retain the opened columns used by both the evaluator and the output sink.
pub(crate) fn new<'scan, 'read, 'cols, I, S, E, F, P>(
    kit: &'scan I,
    inputs: Option<[&'scan S; 2]>,
    ctx: PairContext<'read, S::Cursor<'cols>>,
    compiler: &'scan P,
    eval: E,
    emit: F,
) -> impl BandPathsServicePort + 'scan
where
    I: Instruments,
    'cols: 'read,
    'read: 'scan,
    S: TableRead + 'cols,
    P: FlatEvalServicePort<'read, S::Cursor<'cols>> + 'scan,
    E: FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault> + 'scan,
    F: FnMut([RowNumber; 2], &mut E) -> Result<(), OperatorFault> + 'scan,
{
    BandPathsService::new(kit, inputs, ctx, compiler, eval, emit)
}
