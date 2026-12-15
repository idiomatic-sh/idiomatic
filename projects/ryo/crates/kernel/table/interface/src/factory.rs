//! Construct measured table operations behind their contracts.
use crate::row_lookup::types::IndexSpare;
use crate::table::interface::TableServicePort;
use crate::{row_key, row_lookup, table};
use instrumentation::Instruments;

/// Bind the caller's measurements and worker posting storage.
///
/// Consumers cannot name the implementation or assemble private children.
///
/// ```compile_fail,E0603
/// use ryo_table::row_lookup::service::RowLookupService;
/// ```
///
/// ```compile_fail,E0603
/// use ryo_table::row_key::factory::new;
/// ```
pub fn new(instruments: impl Instruments, spare: IndexSpare) -> impl TableServicePort {
    let keys = row_key::factory::new(instruments.clone());
    let lookup = row_lookup::factory::new(instruments.clone(), spare);
    table::factory::new(instruments, keys, lookup)
}
