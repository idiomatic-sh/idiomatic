//! Resolve deferred syntax patterns on demand.
use crate::prepare::concepts::prefix::types::{PrefixMatcherId, SyntaxPrefixProgram};
use crate::run::concepts::prefix::types::PrefixScratch;
use crate::run::types::PrefixPassInput;
use ryo_table::table::types::{Count, Position};
use ryo_tree::tree_read::types::Presence;

/// Evaluate a deferred matcher in the current file.
pub(crate) trait PatternEvaluation {
    /// Leave the matcher pending when the rarest candidate list exceeds the speculative budget.
    fn eval_pending_matcher(
        &self,
        program: &SyntaxPrefixProgram,
        mid: PrefixMatcherId,
        input: &PrefixPassInput<'_>,
        max_anchor_count: Option<Count>,
        scratch: &mut PrefixScratch,
    );
    /// Evaluate one pending `TreePattern` matcher on demand (optionally bounded by `max_anchor_count`
    /// when invoked speculatively from `StopsService::known`).
    fn evaluate_pattern(
        &self,
        program: &SyntaxPrefixProgram,
        mid: PrefixMatcherId,
        input: &PrefixPassInput<'_>,
        max_anchor_count: Option<Count>,
        scratch: &mut PrefixScratch,
    );
    /// Fast O(1) per-matcher kind-presence prescreen run at the end of `run_active_pass`.
    /// Immediately settles absent-kind or empty-seed `TreePattern`s to `EmptyOwn`/`EmptyWhole` with
    /// zero tree walks; leaves remaining active patterns `Pending*` for lazy on-demand evaluation.
    fn prescreen_pattern_matchers(
        &self,
        program: &SyntaxPrefixProgram,
        input: &PrefixPassInput<'_>,
        own_end: Position,
        has_embedded: Presence,
        scratch: &mut PrefixScratch,
    );
    /// Lazily resolve `Pending*` branches of a `Union` matcher inside `StopsService::known`,
    /// short-circuiting immediately as soon as any branch proves non-empty or falls back.
    fn eval_pending_union(
        &self,
        program: &SyntaxPrefixProgram,
        mid: PrefixMatcherId,
        input: &PrefixPassInput<'_>,
        budget: Option<Count>,
        scratch: &mut PrefixScratch,
    );
}
