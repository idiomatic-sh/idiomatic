//! Publication of a formerly packed dictionary suffix.
use super::types::WriterLine;
use crate::lookup::types::{FragmentHistory, SpellingHash, SymbolSlots, TextId};
use std::sync::Arc;

/// Update immutable membership and spelling indexes on a dictionary branch.
pub(crate) trait History {
    /// Add one completed suffix while respecting the visible ceiling of a branch.
    fn publish_history(
        &self,
        prior: &FragmentHistory,
        part: &Arc<SymbolSlots>,
        line: WriterLine,
        fingerprint: impl Fn(&SymbolSlots, TextId) -> SpellingHash,
    ) -> FragmentHistory;
}
