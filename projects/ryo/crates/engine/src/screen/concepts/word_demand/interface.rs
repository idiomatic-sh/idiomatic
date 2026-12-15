//! Determine which bindings need position words and which words require interning.

use ryo_plan::lower::types::BindingNumber;
use ryo_tree::tree_read::types::Presence;

/// Determine which bindings need position words and which words require interning.
pub(crate) trait WordDemand {
    /// Reports whether `binding` has any pre-fill content word clauses.
    #[must_use = "Inspect presence to decide whether contents pass needs projected position words."]
    fn has_word_clauses(&self, binding: BindingNumber) -> Presence;

    /// Reports whether `binding` evaluates pattern predicates over unseen position words.
    #[must_use = "Inspect presence to decide whether position words must be interned or lookup-only."]
    fn needs_word_interning(&self, binding: BindingNumber) -> Presence;
}
