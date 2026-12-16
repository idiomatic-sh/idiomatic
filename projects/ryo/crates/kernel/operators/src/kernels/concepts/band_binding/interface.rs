//! Select the evaluator and output for one two-source scan.
use crate::compare::schema::ScalarCell;
use crate::compare::types::Scalar;
use crate::kernels::concepts::band::interface::{BandPathsServicePort, BandServicePort};
use crate::kernels::concepts::band::schema::PairContext;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::{
    table::types::RowNumber, table_read::interface::TableReadServicePort as TableRead,
};

/// Bind the chosen two-source algorithm to one reader pair.
pub trait BandBindingServicePort {
    /// Keep evaluation and publication on the original worker through all attempts.
    fn bind<'scan, P>(&'scan self, paths: P) -> impl BandServicePort + 'scan
    where
        P: BandPathsServicePort + 'scan;
}

/// Open a pair over the current worker’s evaluation and publication operations.
pub(crate) trait BandWorkerServicePort {
    /// Absence of a reader pair preserves the caller's fallback path.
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
        F: FnMut([RowNumber; 2], &mut E) -> Result<(), OperatorFault> + 'scan;
}
