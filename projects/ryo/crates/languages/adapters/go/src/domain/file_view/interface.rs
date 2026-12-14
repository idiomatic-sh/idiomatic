//! Contract for the `file_view` domain concept.

use super::types::{GoFile, GoFillScratch, WalkWords};
use crate::domain::language::types::GoFileKind;
use ryo_language::Dictionary;

/// Operations over a walked Go file view and its reusable fill buffers.
pub(crate) trait FileViewServicePort<I: ryo_language::Instruments> {
    /// Borrow the completed tree and this file's reusable buffers.
    fn open<'f>(
        &self,
        tree: super::types::WalkedTree<'f, I>,
        scratch: &'f mut GoFillScratch,
        file_kind: GoFileKind,
    ) -> GoFile<'f, I>;

    /// Wraps a file dictionary and reusable scratch buffer into a shared `WalkWords` view.
    fn words<'w>(
        &self,
        dictionary: &'w mut Dictionary<I>,
        scratch: &'w mut GoFillScratch,
    ) -> WalkWords<'w, I>;

    /// Stream source locations while borrowing the worker's line buffer.
    fn source_location_rows<'a>(
        &'a self,
        tree: &'a super::types::WalkedTree<'_, I>,
        starts: &'a mut Vec<ryo_language::Offset>,
    ) -> impl Iterator<Item = ryo_language::SourceLocationRow> + 'a;
}
