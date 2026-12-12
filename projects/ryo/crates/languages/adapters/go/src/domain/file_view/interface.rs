//! Contract for the `file_view` domain concept.

use super::types::{GoFile, GoFillScratch, WalkWords};
use crate::domain::language::types::GoFileKind;
use ryo_language::Dictionary;

/// Operations over a walked Go file view and its reusable fill buffers.
pub(crate) trait FileView {
    /// File completion bound to the provider's measuring kit.
    type Opener<I: ryo_language::Instruments>: OpenFile;

    /// Bind a handle for opening files throughout the linked provider's lifetime.
    fn opener<I>(&self, instruments: I) -> Self::Opener<I>
    where
        I: ryo_language::Instruments;

    /// Wraps a file dictionary and reusable scratch buffer into a shared `WalkWords` view.
    fn words<'w>(
        &self,
        dictionary: &'w mut Dictionary,
        scratch: &'w mut GoFillScratch,
    ) -> WalkWords<'w>;
}

/// Opens a borrowed file view once syntax writing is complete.
pub(crate) trait OpenFile {
    /// Commit the syntax tree and bind the file's reusable side tables.
    fn open<'f>(
        &self,
        writer: &'f mut ryo_language::FileTreeWriter<'_>,
        request: &ryo_language::WalkRequest<'f>,
        scratch: &'f mut GoFillScratch,
        file_kind: GoFileKind,
    ) -> GoFile<'f>;
}
