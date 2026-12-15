//! Bind table and tree workers to the recorder chosen for this integration fixture.
use ryo_table::table::interface::TableServicePort as _;

/// Select the same grammar, text and posting services for every replay in this suite.
pub(crate) fn new<I>(kit: I) -> impl ryo_language::FileTrees
where
    I: ryo_language::Instruments,
{
    let tables = ryo_table::factory::new(
        kit.clone(),
        ryo_table::row_lookup::types::IndexSpare::default(),
    );
    ryo_tree::factory::new(kit, tables.row_lookup())
}
