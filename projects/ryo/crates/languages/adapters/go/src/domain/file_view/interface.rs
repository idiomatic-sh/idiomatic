//! Contract for the `file_view` domain concept.

use super::types::{LineStarts, WalkedTree};
use ryo_language::Instruments;
use ryo_language::SourceLocationRow;
/// Operations over a walked Go file view and its reusable fill buffers.
pub(crate) trait FileViewServicePort<I: Instruments> {
    /// Stream source locations while borrowing the worker's line buffer.
    fn source_location_rows<'a>(
        &'a self,
        tree: &'a WalkedTree<'_>,
        starts: &'a mut LineStarts,
    ) -> impl Iterator<Item = SourceLocationRow> + 'a;
}
