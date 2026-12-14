//! Contract for the `file_view` domain concept.

use super::types::{GoFile, GoFillScratch, WalkWords};
use crate::domain::language::types::GoFileKind;
use ryo_language::Dictionary;

/// Operations over a walked Go file view and its reusable fill buffers.
pub(crate) trait FileView {
    /// Location projection for a single worker.
    type Locations<'i, I: ryo_language::Instruments + 'i>: Locations;
    /// Borrow the worker instruments for a location stream.
    fn locations<'i, I>(&self, instruments: &'i I) -> Self::Locations<'i, I>
    where
        I: ryo_language::Instruments;

    /// File completion bound to the provider's measuring kit.
    type Opener<I: ryo_language::Instruments>: OpenFile<I>;

    /// Bind a handle for opening files throughout the linked provider's lifetime.
    fn opener<I>(&self, instruments: I) -> Self::Opener<I>
    where
        I: ryo_language::Instruments;

    /// Wraps a file dictionary and reusable scratch buffer into a shared `WalkWords` view.
    fn words<'w, K>(
        &self,
        dictionary: &'w mut Dictionary<K>,
        scratch: &'w mut GoFillScratch,
    ) -> WalkWords<'w, K>
    where
        K: ryo_language::Instruments;
}

/// Opens a borrowed file view once syntax writing is complete.
pub(crate) trait OpenFile<I: ryo_language::Instruments> {
    /// Commit the syntax tree and bind the file's reusable side tables.
    fn open<'f>(
        &self,
        writer: &'f mut ryo_language::FileTreeWriter<'_, I>,
        request: &ryo_language::WalkRequest<'f>,
        scratch: &'f mut GoFillScratch,
        file_kind: GoFileKind,
    ) -> GoFile<'f, I>;
}

/// Projection of a syntax tree into source coordinates.
pub(crate) trait Locations {
    /// Emit all positions, reusing the worker's line buffer.
    fn source_location_rows(
        &self,
        tree: &super::types::WalkedTree<'_, impl ryo_language::Instruments>,
        starts: &mut Vec<ryo_language::Offset>,
        rows: &mut impl ryo_language::Rows<ryo_language::SourceLocationRow>,
    );
}

/// One worker-owned reader of a Go relation.
pub(crate) trait FillItem<I: ryo_language::Instruments>: Send + Sync + 'static
where
    ryo_language::CatalogMembership: From<[Self::Relation; 0]>,
{
    /// The rows this reader writes.
    type Relation: ryo_language::RelationsItem;
    /// Read the current file using the worker's collaborators.
    fn fill(
        &self,
        file: &mut GoFile<'_, I>,
        words: &mut Dictionary<I>,
        rows: &mut impl ryo_language::Rows<<Self::Relation as ryo_language::RelationsItem>::Row>,
    );
}
