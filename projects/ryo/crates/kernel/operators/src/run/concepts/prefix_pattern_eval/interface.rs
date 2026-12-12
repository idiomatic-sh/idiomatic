//! Resolve deferred syntax patterns on demand.
use crate::prepare::concepts::prefix::types::{PrefixMatcherId, SyntaxPrefixProgram};
use crate::run::concepts::prefix::types::PrefixScratch;
use crate::run::types::PrefixPassInput;
use ryo_table::Count;
use ryo_tree::TreeRead;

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
}
