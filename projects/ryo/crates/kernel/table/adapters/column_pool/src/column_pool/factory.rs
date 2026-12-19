//! Bind the column pool to the caller’s instruments.
use super::service::ColumnPoolService;
use instrumentation::Instruments;
use ryo_table::column_pool::interface::ColumnPoolServicePort;
/// Share one bounded registry across the worker group.
pub(crate) fn new(kit: impl Instruments) -> impl ColumnPoolServicePort {
    ColumnPoolService::new(kit)
}
