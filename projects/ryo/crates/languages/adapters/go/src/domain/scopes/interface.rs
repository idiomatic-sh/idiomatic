//! Stream the rows of a Go relation.
use crate::domain::file_view::types::WalkedTree;

/// File-level scope rows for the requested tree.
pub(crate) trait ScopesServicePort {
    /// Stream scope rows from one Go file.
    fn scope_rows<'a>(
        &'a self,
        tree: &'a WalkedTree<'_, impl ryo_language::Instruments>,
    ) -> impl Iterator<Item = ryo_language::ScopeRow> + 'a;
}
