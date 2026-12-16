//! Resolve deferred syntax patterns on demand.
use super::types::{AnchorBudget, PatternState};
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::concepts::prefix::types::{PrefixMatcherId, SyntaxPrefixProgram};
use crate::run::types::PrefixPassInput;
use instrumentation::Instruments;
use ryo_table::table::types::Position;
use ryo_tree::tree_read::types::Presence;

/// Evaluate a deferred matcher in the current file.
pub trait PrefixPatternEvalServicePort {
    /// Recorder shared by this worker's active and speculative evaluations.
    type Kit: Instruments;
    /// Lend the configured recorder to the next file operation.
    fn observer(&self) -> &Self::Kit;
    /// Borrow the file's results and traversal buffers for the lifetime of a pass or probe.
    type File<'a, 'file>: PatternFileServicePort
        + From<(&'a Self, &'a mut PatternState<'file>)>
        + 'a
    where
        Self: 'a,
        'file: 'a;
}

/// Evaluate patterns against the file bound by the worker.
pub trait PatternFileServicePort {
    /// Leave the matcher pending when the rarest candidate list exceeds the speculative budget.
    ///
    /// # Errors
    /// Returns the anchor-selection fault if the compiled pattern is malformed.
    fn eval_pending_matcher(
        self,
        program: &SyntaxPrefixProgram,
        mid: PrefixMatcherId,
        input: &PrefixPassInput<'_>,
        budget: AnchorBudget,
    ) -> Result<(), OperatorFault>;
    /// Fast O(1) per-matcher kind-presence prescreen run at the end of `run_active_pass`.
    /// Immediately settles absent-kind or empty-seed `TreePattern`s to `EmptyOwn`/`EmptyWhole` with
    /// zero tree walks; leaves remaining active patterns `Pending*` for lazy on-demand evaluation.
    fn prescreen_pattern_matchers(
        self,
        program: &SyntaxPrefixProgram,
        input: &PrefixPassInput<'_>,
        own_end: Position,
        has_embedded: Presence,
    );
}
