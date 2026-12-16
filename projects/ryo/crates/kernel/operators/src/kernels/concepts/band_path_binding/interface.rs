//! Select sorted and pushed algorithms before readers are opened.
use crate::compare::schema::ScalarCell;
use crate::compare::types::Scalar;
use crate::kernels::concepts::band_paths::interface::BandPathsServicePort;
use crate::kernels::concepts::band_paths::types::PairContext;
use crate::kernels::concepts::flat_eval::interface::FlatCompilerServicePort;
use crate::operator_catalog::errors::OperatorFault;
use instrumentation::Instruments;
use ryo_table::table::types::RowNumber;
use ryo_table::table_read::interface::TableReadServicePort as TableRead;

/// Select the pair algorithms independently of candidate selection and dispatch.
pub trait BandPathBindingServicePort {
    /// Observer retained for every attempt on this worker.
    type Kit: Instruments;
    /// All open paths borrow this observer.
    fn observer(&self) -> &Self::Kit;
    /// Both attempts borrow the same compiler, evaluator and sink. Other arities
    /// decline the pair path without evaluating or publishing a row.
    type Paths<'scan, 'read, 'cols, S, P, E, F>: BandPathsServicePort
        + 'scan
        + for<'inputs> From<(
            &'scan Self,
            &'inputs [&'scan S],
            PairContext<'read, S::Cursor<'cols>>,
            &'scan P,
            E,
            F,
        )>
    where
        Self: 'scan,
        'cols: 'read,
        'read: 'scan,
        S: TableRead + 'cols,
        P: FlatCompilerServicePort<'read, S::Cursor<'cols>> + 'scan,
        E: FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault> + 'scan,
        F: FnMut([RowNumber; 2], &mut E) -> Result<(), OperatorFault> + 'scan;
}
