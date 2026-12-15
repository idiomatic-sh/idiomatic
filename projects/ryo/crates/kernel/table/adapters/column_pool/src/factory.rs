//! Bind the column pool to the caller’s instruments.
use instrumentation::Instruments;
use ryo_table::column_pool::interface::ColumnPoolServicePort;
/// Share one bounded registry across the worker group.
pub fn new(kit: impl Instruments) -> impl ColumnPoolServicePort {
    crate::column_pool::factory::new(kit)
}
