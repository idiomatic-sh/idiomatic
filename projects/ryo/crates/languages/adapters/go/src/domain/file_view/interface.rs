//! Contract for the `file_view` domain concept.

use super::types::{GoFile, GoFillScratch, WalkWords};
use crate::domain::language::types::GoFileKind;
use crate::domain::syntax::types::Kind;
use ryo_language::{Dictionary, NameText, Offset};

/// Operations over a walked Go file view and its reusable fill buffers.
pub(crate) trait FileView {
    /// Kit of the file writer.
    type Kit: ryo_language::Instruments;
    /// Open the shared Go writer for a source or module tree.
    fn writer<'b, 'w>(
        &self,
        builder: &'b mut ryo_language::FileTreeWriter<'w, Self::Kit>,
    ) -> impl Output
    where
        'w: 'b;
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
        starts: &mut Vec<Offset>,
        rows: &mut impl ryo_language::Rows<ryo_language::SourceLocationRow>,
    );
}

/// Where a file's syntax is written as its elements come. What writes a tree writes it once, through this.
pub(crate) trait Output {
    /// Opens a node of `kind` at `start`.
    fn enter(&mut self, kind: Kind, start: Offset);
    /// Writes a token of `kind` from `start` to `end`, with the text its library decoded from it when it has one.
    fn token(&mut self, kind: Kind, start: Offset, end: Offset, decoded: Option<NameText<'_>>);
    /// Closes the innermost node at `end`.
    fn leave(&mut self, end: Offset);
    /// Records what is said of the file at a place.
    fn diagnose(&mut self, message: NameText<'_>, start: Offset, end: Offset);
}
