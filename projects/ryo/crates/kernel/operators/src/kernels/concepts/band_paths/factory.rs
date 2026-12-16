//! Bind caller-selected dependencies behind the component contract.
use super::types::PairContext;
use crate::compare::schema::ScalarCell;
use crate::compare::types::Scalar;
use crate::operator_catalog::errors::OperatorFault;
use instrumentation::Instruments;
use ryo_table::table::types::RowNumber;
use ryo_table::table_read::interface::TableReadServicePort as TableRead;

use super::interface::BandPathsServicePort;
use super::service::BandPathsService;
use crate::kernels::concepts::flat_eval::interface::FlatCompilerServicePort;

/// Bind opened readers in source order to the supplied compiler, evaluator and sink.
/// A scan with any other arity declines the pair paths before calling the sink.
pub fn new<'scan, 'read, 'cols, I, S, E, F, P>(
    kit: &'scan I,
    inputs: &[&'scan S],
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
    P: FlatCompilerServicePort<'read, S::Cursor<'cols>> + 'scan,
    E: FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault> + 'scan,
    F: FnMut([RowNumber; 2], &mut E) -> Result<(), OperatorFault> + 'scan,
{
    let pair = match inputs {
        [left, right] => Some([*left, *right]),
        _ => None,
    };
    BandPathsService::new(kit, pair, ctx, compiler, eval, emit)
}
