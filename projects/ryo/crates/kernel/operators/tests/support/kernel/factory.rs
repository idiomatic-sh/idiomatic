//! Explicit kernel choices for operator tests and replays.
use instrumentation::Instruments;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_table::row_lookup::types::IndexSpare;
use ryo_table::table::interface::TableServicePort;
use ryo_tree::trees::interface::TreesServicePort;

/// Bind dictionary operations to the recorder chosen by the fixture.
pub(crate) fn symbols<I>(instruments: I) -> impl InternServicePort<Instruments = I>
where
    I: Instruments,
{
    let history = ryo_symbols::history::factory::new(instruments.clone());
    let lookup = ryo_symbols::lookup::factory::new(instruments.clone(), history);
    ryo_symbols::factory::new(instruments, lookup)
}

/// Allocate one spare for this worker's row lookup.
pub(crate) fn tables(kit: impl Instruments) -> impl TableServicePort {
    let keys = ryo_table::row_key::factory::new(kit.clone());
    let lookup = ryo_table::row_lookup::factory::new(kit.clone(), IndexSpare::default());
    ryo_table::factory::new(kit, keys, lookup)
}

/// Select the same grammar, text and posting services for every replay in this suite.
pub(crate) fn trees<I>(kit: I) -> impl TreesServicePort
where
    I: Instruments,
{
    let indexes = tables(kit.clone()).row_lookup();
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
