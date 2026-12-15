//! Read the results and counters of the current file.

use crate::screen::concepts::screen_plan::interface::ScreenPlan;
use crate::screen::types::LocatedNodes;
use ryo_plan::lower::types::BindingNumber;
use ryo_table::table::types::Count;
use ryo_tree::tree_read::types::Presence;

/// Read the results and counters of the current file.
pub trait ScreenResults {
    /// For an `Absent` rule: per carried input, whether this file has none.
    #[must_use = "Inspect the returned Presence slice to skip absent carried inputs."]
    fn absent(&self, binding: BindingNumber) -> &[Presence];

    /// For an `ExactCandidate` rule: the proved nodes, one item per emit.
    fn located<'a>(
        &'a self,
        screens: &'a impl ScreenPlan,
        binding: BindingNumber,
    ) -> impl Iterator<Item = LocatedNodes<'a>>;

    /// New positions indexed on demand in this file; reset at entry and counts only extensions.
    #[must_use = "Read the last-file literal position delta into execution counters."]
    fn literal_positions(&self) -> Count;

    /// Whole bindings reaching witness evaluation after exclusion, before testing all exact roots.
    #[must_use = "Read the last-file distinct pairs delta into execution counters."]
    fn distinct_pairs(&self) -> Count;
}
