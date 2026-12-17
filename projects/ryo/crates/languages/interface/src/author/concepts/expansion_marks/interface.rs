//! Contract for adopting expansion trees and recording macro expansion marks.

use crate::author::concepts::element_reads::types::TableBuilder;
use ryo_table::table::types::Position;
use ryo_tree::tree_read::types::ExpansionId;

/// Attaches adopted subtrees under closed host elements and records expansion origins.
pub trait ExpansionMarksServicePort {
    /// Reopens `host` for appended expansion children that are excluded from the file's own tree.
    fn adopt(&self, builder: &mut TableBuilder<'_>, host: Position);

    /// Records that `element` was produced by `expansion` at `call_site`.
    fn mark_expansion(
        &self,
        builder: &mut TableBuilder<'_>,
        element: Position,
        call_site: Position,
        expansion: ExpansionId,
    );

    /// Closes the adoption started by `adopt` and updates trailing hidden row counts.
    fn release(&self, builder: &mut TableBuilder<'_>);
}
