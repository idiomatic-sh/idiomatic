//! Choose a pattern anchor using the active seed states and native posting counts.
use super::types::AnchorChoice;
use crate::prepare::concepts::prefix::types::{PrefixReg, TreePattern};
use crate::run::concepts::prefix::types::{MatcherFileState, PrefixEpoch};
use ryo_table::table::types::Count;
use ryo_tree::tree_read::types::Presence;

/// Choose a starting register before walking the pattern.
pub(crate) trait AnchorSelection {
    /// Prefer fused seeds and break ties by static branching cost.
    fn select_rarest_anchor<'a>(
        &self,
        pattern: &'a TreePattern,
        states: &[MatcherFileState],
        file_epoch: PrefixEpoch,
        is_own: Presence,
        postings: impl Fn(PrefixReg) -> Count,
    ) -> Option<AnchorChoice<'a>>;
}
