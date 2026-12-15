//! Compose file workers for provider fixtures.
use instrumentation::Instruments;
use ryo_table::row_lookup::types::IndexSpare;
use ryo_table::table::interface::TableServicePort as _;
use ryo_tree::trees::interface::TreesServicePort;

/// Bind the file worker and the reusable index builder to the fixture recorder.
pub fn new<I>(instruments: I) -> impl TreesServicePort
where
    I: Instruments,
{
    let lookup = ryo_table::factory::new(instruments.clone(), IndexSpare::default()).row_lookup();
    ryo_tree::factory::new(instruments, lookup)
}
