//! Contract for the `visibilities` domain concept.
use crate::domain::file_view::types::FileParts;
use ryo_language::{Dictionary, Position, Rows, Tree, VisibilityRow};

/// Operations provided by the `visibilities` domain concept.
pub(crate) trait VisibilitiesServicePort {
    /// Emit each explicit visibility for the declarations that it governs.
    fn visibility_rows(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary,
        rows: &mut impl Rows<VisibilityRow>,
    );

    /// The declarations the visibility at `at` is written on, each by the node its `defines` row is known by: the item, field or variant
    /// that holds it, or, for a `use`, each name its tree binds.
    fn visible<'a>(&self, tree: &'a Tree<'a>, at: Position) -> impl Iterator<Item = Position> + 'a;
}
