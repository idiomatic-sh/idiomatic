//! Scratch records used while seeding active matchers.
use crate::compare::types::LiteralWord;
use crate::prefix::types::{
    MatcherFileState, PrefixEpoch, PrefixHit, PrefixKindDispatch, PrefixScratch,
};
use crate::prepare::concepts::prefix::types::{
    PrefixDispatchOffset, PrefixMatcherId, SyntaxPrefixProgram,
};
use crate::run::types::NativeExtent;
use crate::run::types::PrefixPassInput;
use crate::run::types::TextCarriage;
use crate::steps::types::RelationInput;
use ryo_table::table::types::{Count, Position};
use ryo_tree::tree_read::types::Presence;

/// Cached relation-extent pair avoiding repeated callback lookups inside `seed_active_states`.
#[derive(Clone, Copy)]
pub(super) struct CachedRelationExtent {
    /// Cached relation input ordinal.
    pub(super) relation: RelationInput,
    /// Resolved native extent for `relation`.
    pub(super) extent: NativeExtent,
}

/// Active matcher counts and their initialized file state.
pub(super) struct SeededMatchers<'a> {
    /// File state ready for dispatch.
    pub(super) scratch: &'a mut PrefixScratch,
    /// Active single-node CSR matchers.
    pub(super) single_nodes: Count,
    /// Active multi-hop tree-pattern matchers.
    pub(super) patterns: Count,
    /// Active union matchers.
    pub(super) unions: Count,
}

/// Per-kind position slices and vocabulary metadata passed to `eval_kind_bucket`.
pub(crate) struct KindBucketSlice<'a> {
    /// Interned dictionary word for the active kind.
    pub(super) kind_word: LiteralWord,
    /// Whether elements of this kind carry source text.
    pub(super) carriage: TextCarriage,
    /// Whether the tree contains embedded segments past `own_end`.
    pub(super) has_embedded: Presence,
    /// Host-file positions of this kind (`< own_end`).
    pub(super) own_ids: &'a [Position],
    /// All positions of this kind (host + embedded).
    pub(super) ids: &'a [Position],
}

/// Which matchers participate in a slice pass (`All` on own elements, `WholeOnly` on embedded tail).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ExtentScope {
    /// Both `Own` and `Whole` matchers inspect elements in this slice.
    All,
    /// Only `Whole` matchers inspect embedded elements past `own_end`.
    WholeOnly,
}

/// Borrowed view over a resolved kind-dispatch CSR table.
pub(super) struct KindDispatchView<'a> {
    /// CSR offsets indexed by `u16 KindBits`.
    pub(super) offsets: &'a [PrefixDispatchOffset],
    /// Flat CSR matcher entries.
    pub(super) entries: &'a [PrefixMatcherId],
}

/// Immutable per-kind context shared across matchers during one fused slice scan.
pub(super) struct KindSlice<'a> {
    /// Syntax prefix program supplying matchers and predicates.
    pub(super) program: &'a SyntaxPrefixProgram,
    /// Source and vocabulary for this pass.
    pub(super) input: &'a PrefixPassInput<'a>,
    /// Dictionary word for the active kind.
    pub(super) kind_word: LiteralWord,
    /// Whether elements of the active kind carry text.
    pub(super) carriage: TextCarriage,
    /// Whether any active matcher on this kind inspects element text or base text.
    pub(super) any_needs_text: Presence,
    /// Whether any active matcher on this kind inspects raw source spans.
    pub(super) any_needs_span: Presence,
}

/// Single-node buckets mutate hits and dispatch state without access to the root
/// selection cache, traversal stack, or pending pattern and union queues.
pub(super) struct KindState<'a> {
    /// Current selection epoch.
    pub(super) active_epoch: PrefixEpoch,
    /// Matcher membership in that selection.
    pub(super) active_marks: &'a [PrefixEpoch],
    /// Outcomes for this file.
    pub(super) states: &'a mut [MatcherFileState],
    /// Active checks in this bucket.
    pub(super) kind_active: &'a mut Vec<PrefixMatcherId>,
    /// Packed positions for the file's materializer.
    pub(super) hit_positions: &'a mut Vec<Position>,
    /// Staged multi-kind hits before ordering.
    pub(super) multi_hits: &'a mut Vec<PrefixHit>,
    /// Vocabulary-specific dispatch.
    pub(super) dispatch_cache: &'a mut PrefixKindDispatch,
}
impl<'a> From<&'a mut PrefixScratch> for KindState<'a> {
    fn from(file: &'a mut PrefixScratch) -> Self {
        Self {
            active_epoch: file.active_epoch,
            active_marks: &file.active_marks,
            states: &mut file.states,
            kind_active: &mut file.kind_active,
            hit_positions: &mut file.hit_positions,
            multi_hits: &mut file.multi_hits,
            dispatch_cache: &mut file.dispatch_cache,
        }
    }
}
