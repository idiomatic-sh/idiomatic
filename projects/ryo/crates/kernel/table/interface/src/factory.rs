//! Construct measured table operations behind their contracts.
use crate::row_lookup::types::IndexSpare;
use crate::table::interface::TableServicePort;
use crate::{row_key, row_lookup, table};

/// Bind the caller's measurements and worker posting storage.
pub fn new(
    instruments: impl instrumentation::Instruments,
    spare: IndexSpare,
) -> impl TableServicePort {
    let keys = row_key::factory::new(instruments.clone());
    let lookup = row_lookup::factory::new(instruments.clone(), spare);
    table::factory::new(instruments, keys, lookup)
}
