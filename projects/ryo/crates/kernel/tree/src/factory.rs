//! Bind a worker's tree storage, postings and coordinates once.
use crate::trees::interface::TreesServicePort;
use crate::{locate, numbering, tree_read, tree_text, tree_write};
use instrumentation::Instruments;
use ryo_table::row_lookup::interface::RowLookupServicePort;
/// Configure independently reusable trees and coordinate cursors for one worker.
pub fn new(
    instruments: impl Instruments,
    indexes: impl RowLookupServicePort + 'static,
) -> impl TreesServicePort {
    let kit = instruments.clone();
    let lookup = crate::tree_lookup::factory::new(
        kit.clone(),
        indexes.clone(),
        numbering::factory::new(kit.clone()),
        tree_text::factory::new(kit.clone()),
    );
    crate::trees::factory::new(
        instruments.clone(),
        lookup.clone(),
        move || {
            tree_read::factory::new(
                kit.clone(),
                indexes.clone(),
                numbering::factory::new(kit.clone()),
                lookup.clone(),
                tree_write::factory::new(kit.clone()),
            )
        },
        move || locate::factory::new(instruments.clone()),
    )
}
