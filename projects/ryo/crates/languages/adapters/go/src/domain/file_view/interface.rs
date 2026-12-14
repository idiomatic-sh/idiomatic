//! Contract for the `file_view` domain concept.

use super::types::{GoFile, GoFillScratch, WalkWords};
use crate::domain::language::types::GoFileKind;
use ryo_language::Dictionary;

/// Operations over a walked Go file view and its reusable fill buffers.
pub(crate) trait FileViewServicePort {
    /// Use the same recording type as the worker and its file storage.
    type Instruments: ryo_language::Instruments;

    /// Borrow the completed tree and this file's reusable buffers.
    fn open<'f>(
        &self,
        tree: super::types::WalkedTree<'f, Self::Instruments>,
        scratch: &'f mut GoFillScratch,
        file_kind: GoFileKind,
    ) -> GoFile<'f, Self::Instruments>;

    /// Wraps a file dictionary and reusable scratch buffer into a shared `WalkWords` view.
    fn words<'w>(
        &self,
        dictionary: &'w mut Dictionary<Self::Instruments>,
        scratch: &'w mut GoFillScratch,
    ) -> WalkWords<'w, Self::Instruments>;

    /// Stream source locations while borrowing the worker's line buffer.
    fn source_location_rows<'a>(
        &'a self,
        tree: &'a super::types::WalkedTree<'_, Self::Instruments>,
        starts: &'a mut Vec<ryo_language::Offset>,
    ) -> impl Iterator<Item = ryo_language::SourceLocationRow> + 'a;
}
