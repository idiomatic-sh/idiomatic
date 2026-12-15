//! Contract for the `file_view` domain concept.
use super::types::{GoFile, GoFillScratch, WalkWords, WalkedTree};
use crate::domain::language::types::GoFileKind;
use ryo_language::{Dictionary, Instruments, Offset, SourceLocationRow};

/// Operations over a walked Go file view and its reusable fill buffers.
pub(crate) trait FileViewServicePort<I: Instruments> {
    /// Borrow the completed tree and this file's reusable buffers.
    fn open<'f>(
        &self,
        tree: WalkedTree<'f>,
        scratch: &'f mut GoFillScratch,
        file_kind: GoFileKind,
    ) -> GoFile<'f>;

    /// Wraps a file dictionary and reusable scratch buffer into a shared `WalkWords` view.
    fn words<'w>(
        &self,
        dictionary: &'w mut Dictionary,
        scratch: &'w mut GoFillScratch,
    ) -> WalkWords<'w>;

    /// Stream source locations while borrowing the worker's line buffer.
    fn source_location_rows<'a>(
        &'a self,
        tree: &'a WalkedTree<'_>,
        starts: &'a mut Vec<Offset>,
    ) -> impl Iterator<Item = SourceLocationRow> + 'a;
}
