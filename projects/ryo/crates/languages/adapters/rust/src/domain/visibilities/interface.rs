//! Contract for the `visibilities` domain concept.
use crate::domain::file_view::types::FileParts;
use ryo_language::Dictionary;
use ryo_language::Position;

use ryo_language::VisibilityRow;
use ryo_language::author::concepts::element_reads::types::Tree;

/// Operations provided by the `visibilities` domain concept.
pub(crate) trait VisibilitiesServicePort {
    /// Emit each explicit visibility for the declarations that it governs.
    fn visibility_rows<'a>(
        &'a self,
        file: &'a mut FileParts<'_>,
        words: &'a mut Dictionary,
    ) -> impl Iterator<Item = VisibilityRow> + 'a;

    /// The declarations the visibility at `at` is written on, each by the node its `defines` row is known by: the item, field or variant
    /// that holds it, or, for a `use`, each name its tree binds.
    fn visible<'a>(
        &'a self,
        tree: &'a Tree<'a>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a;
}
