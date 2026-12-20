//! Limits for speculative and requested pattern evaluation.
use crate::prefix::types::PositionStack;
use crate::prefix::types::{
    MatcherFileState, PrefixEpoch, PrefixKindDispatch, PrefixScratch, SpanEpochs,
};
use crate::prepare::concepts::prefix::types::PrefixMatcherId;
use ryo_table::table::types::{Count, Position};

/// Maximum number of anchor candidates that may be visited for one pattern.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnchorBudget {
    /// Stop-policy speculation leaves a larger anchor pending.
    AtMost(Count),
    /// Materialization requires an answer regardless of the number of candidates.
    Unbounded,
}

/// The current file's pattern matches and the buffers needed to walk them.
/// Frontier discovery and active-rule selection remain with the calling pass.
#[derive(Debug)]
pub struct PatternState<'a> {
    /// Epoch against which fused seeds and cached span checks are valid.
    pub file_epoch: PrefixEpoch,
    /// Matcher statuses and hit offsets, indexed by matcher id.
    pub states: &'a mut [MatcherFileState],
    /// Position tuples shared with the caller's materialization path.
    pub hit_positions: &'a mut Vec<Position>,
    /// Worklist consumed during prescreening.
    pub pattern_active: &'a mut Vec<PrefixMatcherId>,
    /// Validation epochs of the current kind buckets.
    pub span_epochs: &'a mut SpanEpochs,
    /// Traversal stack reused across nested axis hops.
    pub desc_stack: &'a mut PositionStack,
    /// Dispatch for the active kind dictionary.
    pub dispatch_cache: &'a mut PrefixKindDispatch,
}

impl<'a> From<&'a mut PrefixScratch> for PatternState<'a> {
    fn from(file: &'a mut PrefixScratch) -> Self {
        Self {
            file_epoch: file.file_epoch,
            states: &mut file.states,
            hit_positions: &mut file.hit_positions,
            pattern_active: &mut file.pattern_active,
            span_epochs: &mut file.span_epochs,
            desc_stack: &mut file.desc_stack,
            dispatch_cache: &mut file.dispatch_cache,
        }
    }
}
