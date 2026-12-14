//! Contract for the `visibilities` domain concept.

use ryo_language::Tree;

/// Operations provided by the `visibilities` domain concept.
pub(crate) trait VisibilitiesServicePort {
    /// Emit each explicit visibility for the declarations that it governs.
    fn visibility_rows(
        &self,
        file: crate::domain::file_view::types::FileParts<'_>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::VisibilityRow>,
    );

    /// The declarations the visibility at `at` is written on, each by the node its `defines` row is known by: the item, field or variant
    /// that holds it, or, for a `use`, each name its tree binds.
    fn visible<'a>(
        &self,
        tree: &'a Tree<'a>,
        at: ryo_language::Position,
    ) -> impl Iterator<Item = ryo_language::Position> + 'a;
}
