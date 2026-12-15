//! Walk a nonempty source over the supplied domain or a native tree domain.
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table_read::interface::TableReadServicePort as TableRead;

/// Walk a nonempty source over the supplied domain or a native tree domain.
pub(crate) trait AxisKernelServicePort {
    /// Walk a nonempty source over the supplied domain or a native tree domain.
    fn run_axis<T>(
        &self,
        source: &impl TableRead,
        domain: Option<T>,
        walk: impl FnOnce(Option<T>) -> Result<(), OperatorFault>,
    ) -> Result<(), OperatorFault>
    where
        T: TableRead;
}
