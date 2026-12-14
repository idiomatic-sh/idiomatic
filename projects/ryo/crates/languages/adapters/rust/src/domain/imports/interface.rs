//! Contract for the `imports` domain concept.

use super::types::{Ending, Import, Imported, Rooting};
use ryo_language::Tree;

/// Operations provided by the `imports` domain concept.
pub(crate) trait ImportsServicePort {
    /// Write each binding from a use tree in leaf order.
    fn static_import_rows(
        &self,
        file: crate::domain::file_view::types::FileParts<'_>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
    ) -> impl Iterator<Item = ryo_language::StaticImportRow>;

    /// The leaves of the `use` tree at `use_tree`, in source order: the trees that name what they bring in, none of the groups above them.
    fn leaves<'a>(
        &self,
        tree: Tree<'a>,
        use_tree: ryo_language::Position,
    ) -> impl Iterator<Item = ryo_language::Position> + 'a;

    /// What the leaf at `leaf` brings in: the name it binds and the path it imports; nothing for a leaf that names nothing.
    fn import_of(
        &self,
        tree: &Tree<'_>,
        symbols: &mut ryo_language::Symbols,
        leaf: ryo_language::Position,
    ) -> Option<Import>;
    /// The path `prefix` followed by the path at `path` (or nothing), and a glob when `ending` is one.
    fn joined(
        &self,
        tree: &Tree<'_>,
        symbols: &mut ryo_language::Symbols,
        prefix: Option<Imported>,
        path: Option<ryo_language::Position>,
        rooting: Rooting,
        ending: Ending,
    ) -> Option<Imported>;
    /// The path the `use` tree at `use_tree` names, with the groups above it: a `self` and a tree that writes no path name the group.
    fn through(
        &self,
        tree: &Tree<'_>,
        symbols: &mut ryo_language::Symbols,
        use_tree: ryo_language::Position,
    ) -> Option<Imported>;
}
