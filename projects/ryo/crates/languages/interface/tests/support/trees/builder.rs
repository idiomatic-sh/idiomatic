//! Bind table and tree workers to the recorder chosen for this integration fixture.
use instrumentation::Instruments;
use ryo_table::row_lookup::types::IndexSpare;
use ryo_tree::trees::interface::TreesServicePort as FileTrees;

/// Select the same grammar, text and posting services for every replay in this suite.
pub(crate) fn new<I>(kit: I) -> impl FileTrees
where
    I: Instruments,
{
    let indexes = ryo_table::row_lookup::factory::new(kit.clone(), IndexSpare::default());
    let lookup = ryo_tree::tree_lookup::factory::new(
        kit.clone(),
        indexes,
        ryo_tree::numbering::factory::new(kit.clone()),
        ryo_tree::tree_text::factory::new(kit.clone()),
    );
    let cursor = kit.clone();
    ryo_tree::factory::new(
        kit.clone(),
        lookup.clone(),
        move || {
            ryo_tree::tree_read::factory::new(
                kit.clone(),
                ryo_tree::numbering::factory::new(kit.clone()),
                lookup.clone(),
                ryo_tree::tree_write::factory::new(kit.clone()),
            )
        },
        move || ryo_tree::locate::factory::new(cursor.clone()),
    )
}
