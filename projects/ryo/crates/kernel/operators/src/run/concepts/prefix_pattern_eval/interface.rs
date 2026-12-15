//! Resolve deferred syntax patterns on demand.
use crate::prepare::concepts::prefix::types::{PrefixMatcherId, SyntaxPrefixProgram};
use crate::run::concepts::prefix::types::PrefixScratch;
use crate::run::types::PrefixPassInput;
use ryo_table::table::types::{Count, Position};
use ryo_tree::tree_read::{interface::TreeReadServicePort as TreeRead, types::Presence};

/// Evaluate a deferred matcher in the current file.
pub(crate) trait PatternEvaluation {
    /// Leave the matcher pending when the rarest candidate list exceeds the speculative budget.
    fn eval_pending_matcher<T>(
        &self,
        program: &SyntaxPrefixProgram,
        mid: PrefixMatcherId,
        input: &PrefixPassInput<'_, T>,
        max_anchor_count: Option<Count>,
        scratch: &mut PrefixScratch,
    ) where
        T: TreeRead;
    /// Evaluate one pending `TreePattern` matcher on demand (optionally bounded by `max_anchor_count`
    /// when invoked speculatively from `StopsService::known`).
    fn evaluate_pattern<T>(
        &self,
        program: &SyntaxPrefixProgram,
        mid: PrefixMatcherId,
        input: &PrefixPassInput<'_, T>,
        max_anchor_count: Option<Count>,
        scratch: &mut PrefixScratch,
    ) where
        T: TreeRead;
    /// Fast O(1) per-matcher kind-presence prescreen run at the end of `run_active_pass`.
    /// Immediately settles absent-kind or empty-seed `TreePattern`s to `EmptyOwn`/`EmptyWhole` with
    /// zero tree walks; leaves remaining active patterns `Pending*` for lazy on-demand evaluation.
    fn prescreen_pattern_matchers<T>(
        &self,
        program: &SyntaxPrefixProgram,
        input: &PrefixPassInput<'_, T>,
        own_end: Position,
        has_embedded: Presence,
        scratch: &mut PrefixScratch,
    ) where
        T: TreeRead;
}
