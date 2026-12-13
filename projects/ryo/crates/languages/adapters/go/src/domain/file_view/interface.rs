//! Contract for the `file_view` domain concept.

use super::types::{GoFile, GoFillScratch, WalkWords};
use crate::domain::language::types::GoFileKind;
use ryo_language::Dictionary;

/// Operations over a walked Go file view and its reusable fill buffers.
pub(crate) trait FileView {
    /// Kit of the file writer.
    type Kit: ryo_language::Instruments;
    /// Encode a node of this file.
    fn node_id(
        &self,
        file: ryo_language::FileId,
        at: ryo_language::Position,
    ) -> ryo_language::NodeId;
    /// Wraps a file dictionary and reusable scratch buffer into a shared `WalkWords` view.
    fn words<'w, K>(
        &self,
        dictionary: &'w mut Dictionary<K>,
        scratch: &'w mut GoFillScratch,
    ) -> WalkWords<'w, K>
    where
        K: ryo_language::Instruments;
    /// Commit the syntax tree and bind the file's reusable side tables.
    fn open<'f>(
        &'f self,
        writer: &'f mut ryo_language::FileTreeWriter<'_, Self::Kit>,
        request: &ryo_language::WalkRequest<'f>,
        scratch: &'f mut GoFillScratch,
        file_kind: GoFileKind,
    ) -> GoFile<'f, Self::Kit>;
    /// Emit all positions, reusing the worker's line buffer.
    fn source_location_rows(
        &self,
        tree: &super::types::WalkedTree<'_, impl ryo_language::Instruments>,
        starts: &mut Vec<ryo_language::Offset>,
        rows: &mut impl ryo_language::Rows<ryo_language::SourceLocationRow>,
    );
}
