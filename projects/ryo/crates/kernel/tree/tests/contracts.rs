//! Public conformance checks run against actual parser storage and readers.
#![cfg(test)]
#[path = "support/instruments/recorder.rs"]
mod recorder;
#[path = "suites/contracts.rs"]
mod suites;

/// Bind the tree and both lazy offset indexes to one test worker.
pub(crate) fn trees<I>(kit: I) -> impl ryo_tree::FileTrees<Instruments = I>
where
    I: instrumentation::Instruments,
{
    use ryo_table::table::interface::TableServicePort as _;
    let service = ryo_table::factory::new(
        kit.clone(),
        ryo_table::row_lookup::types::IndexSpare::default(),
    );
    ryo_tree::FileTreeFactory::new(kit, service.row_lookup())
}
