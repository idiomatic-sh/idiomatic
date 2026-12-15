//! Public conformance checks run against actual parser storage and readers.
#![cfg(test)]
use instrumentation::Instruments;
use ryo_table::row_lookup::types::IndexSpare;
use ryo_table::table::interface::TableServicePort as _;
use ryo_tree::trees::interface::TreesServicePort;
#[path = "support/instruments/recorder.rs"]
mod recorder;
#[path = "suites/contracts.rs"]
mod suites;

/// Bind the tree and both lazy offset indexes to one test worker.
pub(crate) fn trees<I>(kit: I) -> impl TreesServicePort
where
    I: Instruments,
{
    let service = ryo_table::factory::new(kit.clone(), IndexSpare::default());
    ryo_tree::factory::new(kit, service.row_lookup())
}
