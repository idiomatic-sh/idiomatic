//! Bind the caller's selected row services behind the table contract.
use crate::row_key::interface::RowKeyServicePort;
use crate::row_lookup::interface::RowLookupServicePort;
use crate::table::interface::TableServicePort;
use instrumentation::Instruments;

/// Preserve the caller's grouping policy and lookup storage for this worker.
///
/// The implementation and delegated constructor stay private.
///
/// ```compile_fail,E0603
/// use ryo_table::row_lookup::service::RowLookupService;
/// ```
///
/// ```compile_fail,E0603
/// use ryo_table::row_key::service::RowKeyService;
/// ```
///
/// ```compile_fail,E0603
/// use ryo_table::table::factory::new;
/// ```
pub fn new(
    instruments: impl Instruments,
    keys: impl RowKeyServicePort,
    lookup: impl RowLookupServicePort,
) -> impl TableServicePort {
    crate::table::factory::new(instruments, keys, lookup)
}
