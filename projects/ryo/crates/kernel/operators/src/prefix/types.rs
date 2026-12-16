//! Reusable worker-local scratch types for fused single-pass syntax prefix execution.
use crate::compare::types::LiteralWord;
use crate::prepare::concepts::prefix::types::{
    PatternKindDispatch, PrefixDispatchOffset, PrefixFingerprint, PrefixMatcherId,
};
use crate::steps::types::PlanNodeId;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_table::table::types::Position;

/// Generation stamp invalidating worker-local per-file or active-set prefix slots in O(1).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PrefixEpoch(pub u32);

/// Offset into the worker’s sequence of matched tree positions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct PrefixHitOffset(pub u32);

/// Nesting depth of `with_restricted_frame` suspending prefix shortcuts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct PrefixSuspendDepth(pub u32);

/// One staged `(matcher, position)` hit collected during multi-kind or fused multi-matcher scans.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct PrefixHit {
    /// Matcher that accepted `position`.
    pub matcher: PrefixMatcherId,
    /// Matched syntax tree element position.
    pub position: Position,
}

/// Per-file evaluation status for one [`PrefixMatcherId`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MatcherEvalStatus {
    /// Not evaluated in the current file.
    #[default]
    Unevaluated,
    /// Bailed during evaluation (e.g. out-of-bounds span); delegate to `RunService`.
    Fallback,
    /// Evaluated under `NativeExtent::Own` with zero matches.
    EmptyOwn,
    /// Evaluated under `NativeExtent::Whole` with zero matches.
    EmptyWhole,
    /// Evaluated under `NativeExtent::Own` with matches in `hit_positions[hit_start..hit_end]`.
    HitsOwn,
    /// Evaluated under `NativeExtent::Whole` with matches in `hit_positions[hit_start..hit_end]`.
    HitsWhole,
    /// Staging hits in `multi_hits` under `NativeExtent::Own` until `finalize_multi_hits`.
    MultiOwn,
    /// Staging hits in `multi_hits` under `NativeExtent::Whole` until `finalize_multi_hits`.
    MultiWhole,
    /// Pure kind-only matcher evaluated non-empty under `NativeExtent::Own` (read from `FileTree` CSR).
    AllKindsOwn,
    /// Pure kind-only matcher evaluated non-empty under `NativeExtent::Whole` (read from `FileTree` CSR).
    AllKindsWhole,
    /// Multi-hop `TreePattern` eligible under `NativeExtent::Own`, deferred for lazy on-demand evaluation.
    PendingOwn,
    /// Multi-hop `TreePattern` eligible under `NativeExtent::Whole`, deferred for lazy on-demand evaluation.
    PendingWhole,
}

/// A matcher result and the file epoch in which it was produced.
#[derive(Clone, Copy, Debug, Default)]
pub struct MatcherFileState {
    /// This result is valid only during the indicated file epoch.
    pub epoch: PrefixEpoch,
    /// Evaluation status and resolved native extent.
    pub status: MatcherEvalStatus,
    /// Inclusive start offset into the sequence of matched positions.
    pub hit_start: PrefixHitOffset,
    /// Exclusive end offset into the sequence of matched positions.
    pub hit_end: PrefixHitOffset,
}

/// Worker-local lazily resolved CSR dispatch index used when `prepare` received empty `kind_words`.
#[derive(Debug, Default)]
pub struct PrefixKindDispatch {
    /// Fingerprint of the `SyntaxPrefixProgram` this dispatch index was built for.
    pub(crate) fingerprint: PrefixFingerprint,
    /// Runtime `kind_words` snapshot this dispatch index was built against.
    pub(crate) kind_words: Vec<LiteralWord>,
    /// CSR offsets indexed by `u16 KindBits`.
    pub(crate) kind_offsets: Vec<PrefixDispatchOffset>,
    /// Flat CSR matcher entries.
    pub(crate) kind_entries: Vec<PrefixMatcherId>,
    /// Lazily resolved `KindBits` CSR for `TreePattern` matchers.
    pub(crate) pattern_dispatch: PatternKindDispatch,
}

/// Reusable worker-local scratch for single-pass syntax prefix execution and lazy materialization.
#[derive(Debug)]
pub struct PrefixScratch {
    /// Active per-file epoch (bumped in O(1) at file end).
    pub(crate) file_epoch: PrefixEpoch,
    /// Fingerprint of the `SyntaxPrefixProgram` that produced the active `file_epoch` states.
    pub(crate) evaluated_fingerprint: PrefixFingerprint,
    /// Active selection epoch (bumped in O(1) at each `begin_active_selection`).
    pub(crate) active_epoch: PrefixEpoch,
    /// Nesting depth of `with_restricted_frame`; non-zero suspends all prefix shortcuts.
    pub(crate) suspended_depth: PrefixSuspendDepth,
    /// Per-matcher per-file evaluation states indexed by `PrefixMatcherId`.
    pub(crate) states: Vec<MatcherFileState>,
    /// Per-matcher epoch marks indicating membership in `active_list`.
    pub(crate) active_marks: Vec<PrefixEpoch>,
    /// Dense deduplicated list of active `PrefixMatcherId`s for the current file.
    pub(crate) active_list: Vec<PrefixMatcherId>,
    /// Flat contiguous arena of matched tree positions (shrunk to `SOFT_CAP_PREFIX_HITS` in `ended`).
    pub(crate) hit_positions: Vec<Position>,
    /// Reusable staging buffer for multi-kind and multi-matcher hits (shrunk in `ended`).
    pub(crate) multi_hits: Vec<PrefixHit>,
    /// Reusable per-kind scratch listing active non-trivial matchers on the current kind.
    pub(crate) kind_active: Vec<PrefixMatcherId>,
    /// Per-file active multi-hop tree-pattern matchers executed after the single-node CSR pass.
    pub(crate) pattern_active: Vec<PrefixMatcherId>,
    /// Per-file active union matchers prescreened after single-node and pattern prescreening.
    pub(crate) union_active: Vec<PrefixMatcherId>,
    /// Reuse the bounds checks for each extent and grammar kind.
    pub(crate) span_epochs: SpanEpochs,
    /// Reusable stack for `Axis(Descendant)` walks inside multi-hop patterns (shrunk in `ended`).
    pub(crate) desc_stack: Vec<Position>,
    /// Cached CSR dispatch index built once per worker when `prepare` had empty `kind_words`.
    pub(crate) dispatch_cache: PrefixKindDispatch,
    /// Fingerprint of the program cached inside `root_matchers`.
    pub(crate) root_cache_fp: PrefixFingerprint,
    /// Cross-file worker cache mapping each rule root `PlanNodeId` to its frontier `PrefixMatcherId`s.
    pub(crate) root_matchers: FxHashMap<PlanNodeId, Box<[PrefixMatcherId]>>,
    /// Reusable DFS stack for lazy root-matcher discovery.
    pub(crate) walk_stack: Vec<PlanNodeId>,
    /// Reusable visited set for lazy root-matcher discovery.
    pub(crate) walk_visited: FxHashSet<PlanNodeId>,
}

impl Default for PrefixScratch {
    fn default() -> Self {
        Self {
            file_epoch: PrefixEpoch::default(),
            evaluated_fingerprint: PrefixFingerprint::default(),
            // Zero is the unseen mark, including before the first explicit selection.
            active_epoch: PrefixEpoch(1),
            suspended_depth: PrefixSuspendDepth::default(),
            states: Vec::default(),
            active_marks: Vec::default(),
            active_list: Vec::default(),
            hit_positions: Vec::default(),
            multi_hits: Vec::default(),
            kind_active: Vec::default(),
            pattern_active: Vec::default(),
            union_active: Vec::default(),
            span_epochs: SpanEpochs::default(),
            desc_stack: Vec::default(),
            dispatch_cache: PrefixKindDispatch::default(),
            root_cache_fp: PrefixFingerprint::default(),
            root_matchers: FxHashMap::default(),
            walk_stack: Vec::default(),
            walk_visited: FxHashSet::default(),
        }
    }
}

/// Validity epochs of the text spans observed at each syntax extent.
#[derive(Debug, Default)]
pub struct SpanEpochs {
    /// Per-`KindBits` epoch stamps caching span-bounds validity for `upstream_text_kinds` (`Own` extent).
    pub spans_valid_own: Vec<PrefixEpoch>,
    /// Per-`KindBits` epoch stamps caching span-bounds invalidity (`Own` extent).
    pub spans_invalid_own: Vec<PrefixEpoch>,
    /// Per-`KindBits` epoch stamps caching span-bounds validity (`Whole` extent).
    pub spans_valid_whole: Vec<PrefixEpoch>,
    /// Per-`KindBits` epoch stamps caching span-bounds invalidity (`Whole` extent).
    pub spans_invalid_whole: Vec<PrefixEpoch>,
    /// File epoch when every `TextCarriage::Carries` element in `Own` passed span validation.
    pub all_spans_valid_own: PrefixEpoch,
    /// File epoch when at least one `TextCarriage::Carries` element in `Own` failed span validation.
    pub all_spans_invalid_own: PrefixEpoch,
    /// File epoch when every `TextCarriage::Carries` element in `Whole` passed span validation.
    pub all_spans_valid_whole: PrefixEpoch,
    /// File epoch when at least one `TextCarriage::Carries` element in `Whole` failed span validation.
    pub all_spans_invalid_whole: PrefixEpoch,
}

/// A direct prefix result or a request to run the ordinary kernel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrefixResolution<T> {
    /// The current pass answered the request.
    Ready(T),
    /// The ordinary kernel must evaluate this request.
    Fallback,
}

impl<T> From<PrefixResolution<T>> for Option<T> {
    fn from(value: PrefixResolution<T>) -> Self {
        match value {
            PrefixResolution::Ready(answer) => Some(answer),
            PrefixResolution::Fallback => None,
        }
    }
}
