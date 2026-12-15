//! Bind the declaration kind vocabulary to its reader.
use super::super::interface::{VocabulariesItem, VocabularyProjectionServicePort};
use super::item::DeclarationKind;

/// Return the closed vocabulary with the caller’s projection policy.
pub(crate) fn new(projection: impl VocabularyProjectionServicePort) -> impl VocabulariesItem {
    DeclarationKind(projection)
}
