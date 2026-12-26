//! Passive data types for post-structural evaluation, windowing, and comment directives.

use crate::direct_match::schema::{
    BoundSlot, ClauseId, CompiledCondition, DirectBoundNode, DirectHit, FileContext, NodeIdentity,
    RuleOrdinal, SlotAncKinds, SourceBytes,
};
use compact_str::CompactString;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::walk::concepts::syntax_stream::schema::{
    ExpressionKey, FloatPrecision, SyntaxValue,
};
use ryo_language::{ByteSpan, Flag, Offset, SyntaxProperty};
use ryo_plan::pattern_plan::types::PolicyRequest;
use ryo_table::table::types::Count;
use std::borrow::Cow;

/// Typed scalar integer produced during condition and window evaluation.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct EvalInt(pub(super) i64);

/// Typed borrowed or owned byte buffer for scalar condition values.
#[repr(transparent)]
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct EvalBytes<'a>(pub(super) Cow<'a, [u8]>);

/// Typed borrowed float key string for scalar comparison.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct EvalFloatKey<'a>(pub(super) &'a str);

/// Typed owned rendered collection item text.
#[repr(transparent)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct RenderedItem(pub(super) CompactString);

/// Typed owned byte buffer for encoded tuple comparisons.
#[repr(transparent)]
#[derive(Default)]
pub(super) struct TupleBuf(pub(super) Vec<u8>);

/// Typed borrowed byte slice key for distinct regex match sets.
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct MatchSlice<'a>(pub(super) &'a [u8]);

/// Typed borrowed directive rule-name target key.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct DirectiveTarget<'a>(pub(super) &'a [u8]);

/// Inclusive-start / exclusive-end span pair used for deduplication and suppression ranges.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct EvalSpanKey {
    pub(super) start: Offset,
    pub(super) end: Offset,
}

/// Rule + structural identity key for earliest-span selection and exclusion matching.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct HitKey {
    pub(super) rule: RuleOrdinal,
    pub(super) id: NodeIdentity,
}

/// Combined exclusion key `(HitKey, EvalSpanKey)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct ExcludedKey {
    pub(super) hit: HitKey,
    pub(super) span: EvalSpanKey,
}

/// Grouping key for window aggregates across surviving structural rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct WinKey {
    pub(super) clause: ClauseId,
    pub(super) id: NodeIdentity,
    pub(super) span: EvalSpanKey,
}

/// One published finding together with its matched structural anchor.
#[derive(Clone, Copy, Debug)]
pub(super) struct PublishedHit<N> {
    pub(super) hit: DirectHit,
    pub(super) anchor: DirectBoundNode<N>,
}

/// One comment-governed hit awaiting directive filtering.
#[derive(Clone, Copy, Debug)]
pub(super) struct GovernedHit<N> {
    pub(super) published: PublishedHit<N>,
    pub(super) clause: ClauseId,
}

/// One comment-directive audit request recorded during clause evaluation.
#[derive(Clone, Copy, Debug)]
pub(super) struct AuditRequest {
    pub(super) rule: RuleOrdinal,
    pub(super) clause: ClauseId,
}

/// Whether a range-scoped directive suppresses overlapping hits or requires whole-span containment.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum RangeMatchMode {
    Overlap,
    Contain,
}

/// One span suppression range paired with its matching mode.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct MarkedRange {
    pub(super) span: EvalSpanKey,
    pub(super) mode: RangeMatchMode,
}

/// Line and span suppression marks indexed from file comments.
#[derive(Default)]
pub(super) struct DirectiveMarks {
    pub(super) lines: FxHashSet<Count>,
    pub(super) ranges: Vec<MarkedRange>,
}

/// Scope kind of one parsed comment directive for unused-directive auditing.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum DirectiveScope {
    File,
    Lines { start: Count, end: Count },
    Range(MarkedRange),
}

/// One listed code entry inside a parsed directive.
pub(super) struct DirectiveCode<'a> {
    pub(super) name: DirectiveTarget<'a>,
    pub(super) used: Flag,
    pub(super) duplicate: Flag,
    pub(super) auditable: Flag,
}

/// One parsed comment directive tracked during suppression auditing.
pub(super) struct AuditedDirective<'a> {
    pub(super) span: EvalSpanKey,
    pub(super) scope: DirectiveScope,
    pub(super) blanket: Flag,
    pub(super) blanket_used: Flag,
    pub(super) codes: Vec<DirectiveCode<'a>>,
}

/// Classification of whether a comment and matched directive sit standalone on a physical line.
#[derive(Clone, Copy)]
pub(super) enum StandaloneIndent<'a> {
    /// Non-indentation bytes precede the comment on its line.
    Trailing,
    /// Comment starts on its own line, but non-whitespace comment text precedes the directive span.
    OwnLineEmbedded,
    /// Only indentation bytes precede the comment and only horizontal whitespace precedes the span.
    Standalone(SourceBytes<'a>),
}

/// One open block-disable directive awaiting a matching enable or dedent boundary.
pub(super) struct OpenDisable<'a> {
    pub(super) key: Vec<DirectiveTarget<'a>>,
    pub(super) implicit_end: Offset,
    pub(super) audit_index: Count,
    pub(super) flat: Flag,
}

/// Lazily initialized per-file policy facts without interior mutability.
pub(super) enum PolicyCache<F> {
    Empty,
    Ready(F),
}

/// Effective block-disable scope decision derived from surrounding code indentation.
#[derive(Clone, Copy)]
pub(super) enum DisableIndent<'a> {
    /// Comment indentation violates surrounding block indentation rules.
    Invalid,
    /// Valid block-disable governed by the returned effective indentation prefix.
    Valid(SourceBytes<'a>),
}

/// Accumulated evaluation output for one file.
pub(super) struct OutState<N, F> {
    pub(super) published: Vec<PublishedHit<N>>,
    pub(super) governed: Vec<GovernedHit<N>>,
    pub(super) audits: Vec<AuditRequest>,
    pub(super) excluded: FxHashSet<ExcludedKey>,
    pub(super) earliest: FxHashMap<HitKey, EvalSpanKey>,
    pub(super) line_starts: Vec<Count>,
    pub(super) policy_facts: PolicyCache<F>,
}

/// Condition evaluation rejection reason.
#[derive(Clone, Copy)]
pub(super) enum EvalReject {
    Undefined,
    Mismatch,
}

/// Evaluated scalar value in a `where` condition.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Scalar<'a> {
    Number(EvalInt),
    Bytes(EvalBytes<'a>),
    Expression(&'a ExpressionKey),
    Float(EvalFloatKey<'a>, &'a FloatPrecision),
}

/// Materialized semantic fact for one `(slot, property)` pair.
#[derive(Clone)]
pub(super) struct FactEntry {
    pub(super) slot: Count,
    pub(super) prop: SyntaxProperty,
    pub(super) val: SyntaxValue,
}

/// One surviving structural hit together with its materialized facts.
pub(super) struct FactRow<N> {
    pub(super) bindings: Vec<BoundSlot<N>>,
    pub(super) facts: Vec<FactEntry>,
    pub(super) anc_kinds: Vec<SlotAncKinds>,
}

/// Materialized operator token span for one `(slot, MatchProperty::Op)` read.
#[derive(Clone, Copy)]
pub(super) struct OpEntry {
    pub(super) slot: Count,
    pub(super) span: ByteSpan,
}

/// Borrowed context for evaluating a scalar `where` condition.
pub(super) struct EvalCtx<'a, N> {
    pub(super) bindings: &'a [BoundSlot<N>],
    pub(super) source: SourceBytes<'a>,
    pub(super) file: FileContext<'a>,
    pub(super) line_starts: &'a [Count],
    pub(super) facts: &'a [FactEntry],
    pub(super) ops: &'a [OpEntry],
    pub(super) anc_kinds: &'a [SlotAncKinds],
    pub(super) child_counts: &'a [EvalInt],
    pub(super) window: Result<EvalInt, EvalReject>,
}

/// Outcome of projecting a matched clause's bindings into a `PublishedHit`.
pub(super) enum ProjectedHit<N> {
    /// Required bound slot was absent or produced an inverted span.
    Skip,
    /// Projected diagnostic hit and its matched structural anchor.
    Hit(PublishedHit<N>),
}

/// Running maximum accumulator for `PriorMax` window series.
#[derive(Clone, Copy)]
pub(super) enum PriorBest {
    Unset,
    Max(EvalInt),
}

/// Which end of a byte slice to strip.
#[derive(Clone, Copy)]
pub(super) enum AffixSide {
    Prefix,
    Suffix,
}

/// Binary integer arithmetic operator.
#[derive(Clone, Copy)]
pub(super) enum ArithOp {
    Add,
    Sub,
}

/// Outcome of classifying one projected hit against extent and policy state.
pub(super) enum RecordAction<'a, N> {
    Done,
    CheckSuppress {
        req: &'a PolicyRequest,
        cand: PublishedHit<N>,
    },
}

/// Precomputed window aggregate bound to its owning condition.
#[derive(Clone, Copy)]
pub(super) struct WindowValue<'a> {
    pub(super) cond: &'a CompiledCondition,
    pub(super) value: Result<EvalInt, EvalReject>,
}
