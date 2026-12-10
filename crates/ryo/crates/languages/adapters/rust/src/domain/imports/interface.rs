//! Contract for the `imports` domain concept.

use super::types::Import;
use ryo_language::Tree;

/// Operations provided by the `imports` domain concept.
pub(crate) trait Imports {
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
