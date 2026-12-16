//! Choose a pattern anchor using the active seed states and native posting counts.
use super::types::{AnchorChoice, ChildCountOutcome, EvalOutcome, GuardEvalCtx};
use crate::file_resources::types::OpenFileBytes;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::prefix::types::{MatcherFileState, PrefixEpoch};
use crate::prepare::concepts::prefix::constants::MAX_PATTERN_REGS;
use crate::prepare::concepts::prefix::types::{
    BytePredicate, ChildCountSpec, NodeCheck, PatternGuard, PrefixReg, TreePattern,
};
use crate::run::types::{PrefixPassInput, TextCarriage};
use ryo_symbols::lookup::types::TextBytes;
use ryo_table::table::types::{Count, Position};
use ryo_tree::tree_lookup::interface::TreeLookupServicePort;
use ryo_tree::tree_read::types::{FileColumns, Presence};

/// Choose a starting register before walking the pattern.
pub trait PrefixMatchServicePort: ObservationServicePort {
    /// Prefer fused seeds and break ties by static branching cost.
    ///
    /// # Errors
    /// Returns `WrongBinding` if no anchor was compiled or an anchor references a missing register.
    fn select_rarest_anchor<'a>(
        &self,
        pattern: &'a TreePattern,
        states: &[MatcherFileState],
        file_epoch: PrefixEpoch,
        is_own: Presence,
        postings: impl Fn(PrefixReg) -> Count,
    ) -> Result<AnchorChoice<'a>, OperatorFault>;
    /// Configured syntax lookup.
    type Reader: TreeLookupServicePort;
    /// Resolve syntax positions through the reader selected by the worker.
    fn reader(&self) -> &Self::Reader;
    /// Evaluate all pairwise, ordinal, and child-count guards on the fully bound `regs`.
    fn eval_pattern_guards(
        &self,
        ctx: &GuardEvalCtx<'_>,
        guards: &[PatternGuard],
        child_counts: &[ChildCountSpec],
        regs: &[Position; MAX_PATTERN_REGS],
    ) -> EvalOutcome;
    /// Count visible direct children of `parent` satisfying `spec` under `ctx`.
    fn count_matching_children(
        &self,
        ctx: &GuardEvalCtx<'_>,
        parent: Position,
        spec: &ChildCountSpec,
    ) -> ChildCountOutcome;
    /// Evaluate a complete `NodeCheck` on tree position `pos` with zero dictionary interning.
    fn eval_node_check(
        &self,
        file: &PrefixPassInput<'_>,
        check: &NodeCheck,
        predicates: &[BytePredicate],
        pos: Position,
    ) -> EvalOutcome;
    /// Check that a text-carrying token has either a decoded value or an in-bounds span.
    ///
    /// # Errors
    /// Returns an invalid span fault if the token cannot be read from the file.
    fn validate_text_span(
        &self,
        tree: &FileColumns,
        source: OpenFileBytes<'_>,
        text_kinds: &[TextCarriage],
        at: Position,
    ) -> Result<(), OperatorFault>;
    /// Extract element `text` bytes matching `native_tables::native_word`.
    ///
    /// # Errors
    /// Returns `InvalidSpan` if the token must be read from outside the source.
    fn resolve_text<'file>(
        &self,
        tree: &'file FileColumns,
        source: OpenFileBytes<'file>,
        pos: Position,
        carriage: TextCarriage,
    ) -> Result<TextBytes<'file>, OperatorFault>;
}
