//! Compose file workers for provider fixtures.
use ryo_table::table::interface::TableServicePort as _;

/// Bind the file worker and the reusable index builder to the fixture recorder.
pub fn new<I>(instruments: I) -> impl ryo_tree::trees::interface::TreesServicePort
where
    I: instrumentation::Instruments,
{
    let lookup = ryo_table::factory::new(
        instruments.clone(),
        ryo_table::row_lookup::types::IndexSpare::default(),
    )
    .row_lookup();
    ryo_tree::factory::new(instruments, lookup)
}
