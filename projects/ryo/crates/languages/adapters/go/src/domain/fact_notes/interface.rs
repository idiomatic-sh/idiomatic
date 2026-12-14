//! Contract for the `fact_notes` domain concept.

use super::types::Note;
use crate::domain::file_view::types::WalkedTree;

/// Operations for extracting per-file import notes from a walked Go syntax tree.
pub(crate) trait FactNotesServicePort: Send + Sync + 'static {
    /// Extracts all valid import specs from `tree` in source order.
    fn noted(&self, tree: &WalkedTree<'_, impl ryo_language::Instruments>) -> Note;
}
