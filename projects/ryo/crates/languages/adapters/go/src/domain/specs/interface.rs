//! Stream the rows of a Go relation.
use crate::domain::file_view::types::{WalkWords, WalkedTree};

/// File-level resolves rows for the requested tree.
pub(crate) trait SpecsServicePort {
    /// Stream resolves rows from one Go file.
    fn resolves_rows<'a>(
        &'a self,
        tree: &'a WalkedTree<'_, impl ryo_language::Instruments>,
        words: &'a WalkWords<'_, impl ryo_language::Instruments>,
    ) -> impl Iterator<Item = ryo_language::ResolvesRow> + 'a;
}
