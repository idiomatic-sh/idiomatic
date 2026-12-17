//! Contract for the `imports` domain concept.
use super::types::Import;
use crate::domain::file_view::types::FileParts;
use ryo_language::Dictionary;
use ryo_language::Position;
use ryo_language::StaticImportRow;
use ryo_language::author::concepts::element_reads::types::Tree;
use ryo_language::author::concepts::symbol_table::types::Symbols;

/// Operations provided by the `imports` domain concept.
pub(crate) trait ImportsServicePort {
    /// Write each binding from a use tree in leaf order.
    fn static_import_rows<'a>(
        &'a self,
        file: FileParts<'a>,
        words: &'a mut Dictionary,
    ) -> impl Iterator<Item = StaticImportRow> + 'a;

    /// The leaves of the `use` tree at `use_tree`, in source order: the trees that name what they bring in, none of the groups above them.
    fn leaves<'a>(
        &'a self,
        tree: Tree<'a>,
        use_tree: Position,
    ) -> impl Iterator<Item = Position> + 'a;

    /// What the leaf at `leaf` brings in: the name it binds and the path it imports; nothing for a leaf that names nothing.
    fn import_of(&self, tree: &Tree<'_>, symbols: &mut Symbols, leaf: Position) -> Option<Import>;
}
