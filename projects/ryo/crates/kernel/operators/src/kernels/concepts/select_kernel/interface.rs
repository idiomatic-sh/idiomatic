//! Apply the bound selection to its nonempty reader set.
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table_read::interface::TableReadServicePort as TableRead;

/// Apply the bound selection to its nonempty reader set.
pub(crate) trait SelectKernelServicePort {
    /// An empty source eliminates the entire product before any candidates are visited.
    fn select_rows<T>(
        &self,
        inputs: &[T],
        scan: impl FnOnce() -> Result<(), OperatorFault>,
    ) -> Result<(), OperatorFault>
    where
        T: TableRead;
}
