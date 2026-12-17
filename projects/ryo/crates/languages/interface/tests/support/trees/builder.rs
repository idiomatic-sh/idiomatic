//! Bind table and tree workers to the recorder chosen for this integration fixture.
use instrumentation::Instruments;
use ryo_table::row_lookup::types::IndexSpare;
use ryo_table::table::interface::TableServicePort as _;
use ryo_tree::trees::interface::TreesServicePort as FileTrees;

/// Select the same grammar, text and posting services for every replay in this suite.
pub(crate) fn new<I>(kit: I) -> impl FileTrees
where
    I: Instruments,
{
    let tables = ryo_table::factory::new(kit.clone(), IndexSpare::default());
    ryo_tree::factory::new(kit, tables.row_lookup())
}
