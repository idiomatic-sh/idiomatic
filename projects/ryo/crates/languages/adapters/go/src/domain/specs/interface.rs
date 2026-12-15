//! Stream the rows of a Go relation.
use crate::domain::file_view::types::{WalkWords, WalkedTree};
use ryo_language::ResolvesRow;

/// File-level resolves rows for the requested tree.
pub(crate) trait SpecsServicePort {
    /// Stream resolves rows from one Go file.
    fn resolves_rows<'a>(
        &'a self,
        tree: &'a WalkedTree<'_>,
        words: &'a WalkWords<'_>,
    ) -> impl Iterator<Item = ResolvesRow> + 'a;
}
