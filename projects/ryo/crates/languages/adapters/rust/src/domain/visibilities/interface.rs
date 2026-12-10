//! Contract for the `visibilities` domain concept.

use ryo_language::Tree;

/// Operations provided by the `visibilities` domain concept.
pub(crate) trait Visibilities {
    /// The declarations the visibility at `at` is written on, each by the node its `defines` row is known by: the item, field or variant
    /// that holds it, or, for a `use`, each name its tree binds.
    fn visible<'a>(
        &self,
        tree: &'a Tree<'a>,
        at: ryo_language::Position,
    ) -> impl Iterator<Item = ryo_language::Position> + 'a;
}
