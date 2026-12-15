//! Bind the dependency origin vocabulary to its reader.
use super::super::interface::{VocabulariesItem, VocabularyProjectionServicePort};
use super::item::DependencyOrigin;

/// Return the closed vocabulary with the caller’s projection policy.
pub(crate) fn new(projection: impl VocabularyProjectionServicePort) -> impl VocabulariesItem {
    DependencyOrigin(projection)
}
