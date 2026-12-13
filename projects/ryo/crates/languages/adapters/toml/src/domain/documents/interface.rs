//! Contract for classifying TOML document key elements.

use super::types::{Header, Keyness};
use crate::domain::file_view::types::TomlSyntax;
use crate::domain::syntax::types::Kind;
use ryo_language::Position;

/// Operations classifying document key parts.
pub(crate) trait Documents {
    /// The file-wide operation bound to a worker.
    type Reader<'i, I: ryo_language::Instruments + 'i>: VisitDocument;
    /// Borrow the requesting worker's kit for one document.
    fn reader<'i, I>(&self, instruments: &'i I) -> Self::Reader<'i, I>
    where
        I: ryo_language::Instruments;

    /// Whether an element of `kind` can be a part of a key.
    fn keyness(&self, kind: Kind) -> Keyness;
}

/// Traverse the key-values and headers of a walked document with their current owner.
pub(crate) trait VisitDocument {
    /// A header establishes the owner of subsequent entries, or refuses the block.
    fn visit_document<D>(
        &self,
        tree: &TomlSyntax<'_, impl ryo_language::Instruments>,
        root: Position,
        document: &mut D,
        open: impl FnMut(&mut D, Header) -> Option<Position>,
        pair: impl FnMut(&mut D, Position, Position),
    );
}
