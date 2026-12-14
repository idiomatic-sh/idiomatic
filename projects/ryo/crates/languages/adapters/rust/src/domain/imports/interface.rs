//! Contract for the `imports` domain concept.

use super::types::Import;
use ryo_language::Tree;

/// Operations provided by the `imports` domain concept.
pub(crate) trait ImportsServicePort {
    /// Write each binding from a use tree in leaf order.
    fn static_import_rows(
        &self,
        file: crate::domain::file_view::types::FileParts<'_>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::StaticImportRow>,
    );

    /// The leaves of the `use` tree at `use_tree`, in source order: the trees that name what they bring in, none of the groups above them.
    fn leaves<'a>(
        &self,
        tree: &'a Tree<'a>,
        use_tree: ryo_language::Position,
    ) -> impl Iterator<Item = ryo_language::Position> + 'a;

    /// What the leaf at `leaf` brings in: the name it binds and the path it imports; nothing for a leaf that names nothing.
    fn import_of(
        &self,
        tree: &Tree<'_>,
        symbols: &mut ryo_language::Symbols,
        leaf: ryo_language::Position,
    ) -> Option<Import>;
}
