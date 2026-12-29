//! Passive data types for post-structural evaluation, windowing, and comment directives.

use crate::direct_match::schema::internal::{
    AncCountQuery, DirectBoundNode, PartitionKey, SlotAncCount,
};
use crate::direct_match::schema::{
    BoundSlot, ClauseId, CompiledCondition, DirectHit, FileContext, NodeIdentity, RuleOrdinal,
    SourceBytes,
};
use compact_str::CompactString;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::walk::concepts::syntax_stream::schema::{
    ExpressionKey, FloatPrecision, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree::schema::ScopedDirective;
use ryo_language::{ByteSpan, Flag, Offset, SyntaxProperty};
use ryo_plan::pattern_plan::types::PolicyScope;
use ryo_table::table::types::Count;
use std::borrow::Cow;
use std::rc::Rc;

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
    /// Inclusive start byte offset.
    pub(super) start: Offset,
    /// Exclusive end byte offset.
    pub(super) end: Offset,
}

/// Rule + structural identity key for earliest-span selection and exclusion matching.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct HitKey {
    /// Rule ordinal owning the finding.
    pub(super) rule: RuleOrdinal,
    /// Structural identity of the finding anchor.
    pub(super) id: NodeIdentity,
}

/// Combined exclusion key `(HitKey, EvalSpanKey)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct ExcludedKey {
    /// Rule and structural identity of the excluded finding.
    pub(super) hit: HitKey,
    /// Span of the excluded finding.
    pub(super) span: EvalSpanKey,
}

/// Grouping key for window aggregates across surviving structural rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct WinKey {
    /// Clause ordinal owning the grouped rows.
    pub(super) clause: ClauseId,
    /// Structural identity of the group anchor.
    pub(super) id: NodeIdentity,
    /// Byte span of the group anchor.
    pub(super) span: EvalSpanKey,
}

/// Compact structural anchor stored inside `PublishedHit` (omits redundant `SyntaxToken` already in `DirectHit::id`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum HitAnchor<N> {
    /// Bound directly to an AST node handle.
    Node(N),
    /// Bound to a lexical token owned by AST node `N` (span & kind live in `DirectHit::id`).
    Token(N),
    /// Bound to a synthetic leaf span (regex capture, file, or line).
    Leaf,
}

impl<N> From<DirectBoundNode<N>> for HitAnchor<N> {
    #[inline]
    fn from(bound: DirectBoundNode<N>) -> Self {
        match bound {
            DirectBoundNode::Node(node) => Self::Node(node),
            DirectBoundNode::Token { owner, .. } => Self::Token(owner),
            DirectBoundNode::Leaf => Self::Leaf,
        }
    }
}

/// One published finding together with its compact matched structural anchor.
#[derive(Clone, Copy, Debug)]
pub(super) struct PublishedHit<N> {
    /// Diagnostic hit payload.
    pub(super) hit: DirectHit,
    /// Matched structural anchor for duplicate filtering.
    pub(super) anchor: HitAnchor<N>,
}

/// One comment-governed hit awaiting directive filtering.
#[derive(Clone, Copy, Debug)]
pub(super) struct GovernedHit<N> {
    /// Candidate published finding.
    pub(super) published: PublishedHit<N>,
    /// Clause ordinal that produced this finding.
    pub(super) clause: ClauseId,
}

/// One comment-directive audit request recorded during clause evaluation.
#[derive(Clone, Copy, Debug)]
pub(super) struct AuditRequest {
    /// Rule ordinal that reports unused directives.
    pub(super) rule: RuleOrdinal,
    /// Clause ordinal carrying the audit policy.
    pub(super) clause: ClauseId,
}

/// Whether a range-scoped directive suppresses overlapping hits or requires whole-span containment.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum RangeSpanScope {
    /// Suppress any hit overlapping the directive span.
    Overlap,
    /// Suppress only hits fully contained inside the directive span.
    Contain,
}

/// One span suppression range paired with its matching semantics.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct MarkedRange {
    /// Byte span governed by this directive range.
    pub(super) span: EvalSpanKey,
    /// Overlap or containment matching semantics.
    pub(super) scope: RangeSpanScope,
}

/// Line and span suppression marks indexed from file comments.
pub(super) struct DirectiveMarks {
    /// Zero-based line numbers suppressed by directives.
    pub(super) lines: FxHashSet<Count>,
    /// Byte span ranges suppressed by directives.
    pub(super) ranges: Vec<MarkedRange>,
}

impl DirectiveMarks {
    /// Creates an empty directive mark set.
    pub(super) fn empty() -> Self {
        Self {
            lines: FxHashSet::default(),
            ranges: Vec::new(),
        }
    }
}

/// Scope kind of one parsed comment directive for unused-directive auditing.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum DirectiveScope {
    /// Applies to the entire file.
    File,
    /// Applies to an inclusive range of zero-based line numbers.
    Lines {
        /// First suppressed line index.
        start: Count,
        /// Last suppressed line index.
        end: Count,
    },
    /// Applies to a byte-span range.
    Range(MarkedRange),
}

/// One listed code entry inside a parsed directive.
pub(super) struct DirectiveCode<'a> {
    /// Raw rule code bytes named in the directive.
    pub(super) name: DirectiveTarget<'a>,
    /// Raised when this code suppressed at least one hit.
    pub(super) used: Flag,
    /// Raised when this code appeared more than once in the same directive.
    pub(super) duplicate: Flag,
    /// Raised when this code is eligible for unused-directive auditing.
    pub(super) auditable: Flag,
}

/// One parsed comment directive tracked during suppression auditing.
pub(super) struct AuditedDirective<'a> {
    /// Diagnostic span of the directive itself.
    pub(super) span: EvalSpanKey,
    /// Scope covered by the directive.
    pub(super) scope: DirectiveScope,
    /// Raised when the directive has no explicit code list.
    pub(super) blanket: Flag,
    /// Raised when a blanket directive suppressed at least one hit.
    pub(super) blanket_used: Flag,
    /// Explicit rule codes listed in the directive.
    pub(super) codes: Box<[DirectiveCode<'a>]>,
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
    /// Listed rule-code targets opened by this disable directive.
    pub(super) key: Box<[DirectiveTarget<'a>]>,
    /// Implicit end offset from dedent or end of file.
    pub(super) implicit_end: Offset,
    /// Index of the corresponding entry in the parsed directive vector.
    pub(super) audit_index: Count,
    /// Raised for flat disable directives that ignore indentation nesting.
    pub(super) flat: Flag,
}

/// Lazily initialized per-file scoped attribute directives without interior mutability.
pub(super) enum ScopedDirectivesCache {
    /// Scoped directives have not yet been queried for this file.
    Unloaded,
    /// Scoped directives have been loaded once from `tree.scoped_directives`.
    Loaded(Vec<ScopedDirective>),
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
pub(super) struct OutState<N> {
    /// Unconditionally published findings awaiting deduplication.
    pub(super) published: Vec<PublishedHit<N>>,
    /// Comment-governed findings awaiting directive filtering.
    pub(super) governed: Vec<GovernedHit<N>>,
    /// Unused-directive audit requests recorded for this file.
    pub(super) audits: Vec<AuditRequest>,
    /// Excluded `(HitKey, EvalSpanKey)` entries.
    pub(super) excluded: FxHashSet<ExcludedKey>,
    /// Earliest observed span per `HitKey` for `MatchExtent::First`.
    pub(super) earliest: FxHashMap<HitKey, EvalSpanKey>,
    /// Lazily populated per-file scoped attribute directives.
    pub(super) scoped_directives: ScopedDirectivesCache,
}

/// Condition evaluation rejection reason.
#[derive(Clone, Copy)]
pub(super) enum EvalReject {
    /// An operand or fact was absent or overflowed.
    Undefined,
    /// Operands evaluated cleanly, but the predicate did not hold.
    Mismatch,
    /// Compiled contract invariant failed (e.g. missing `AncCountQuery` evidence); must surface `WalkError::Library`.
    LibraryFault,
}

/// Shared owned scalar value for precomputed group-window and file-stream slots.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) enum WinScalar {
    /// Signed 64-bit integer scalar.
    Number(EvalInt),
    /// Shared immutable byte sequence (O(1) refcount share across streamed rows).
    Bytes(Rc<[u8]>),
}

impl WinScalar {
    /// Share this window scalar in O(1) without duplicating backing bytes.
    #[inline]
    pub(super) fn share(&self) -> Self {
        match self {
            Self::Number(num) => Self::Number(*num),
            Self::Bytes(bytes) => Self::Bytes(Rc::clone(bytes)),
        }
    }
}

/// Evaluated scalar value in a `where` condition.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Scalar<'a> {
    /// Signed 64-bit integer scalar.
    Number(EvalInt),
    /// Borrowed or owned byte slice scalar.
    Bytes(EvalBytes<'a>),
    /// Structural expression comparison key.
    Expression(&'a ExpressionKey),
    /// Canonical floating-point ordering key paired with precision metadata.
    Float(EvalFloatKey<'a>, &'a FloatPrecision),
}

/// Zero-`Rc` materialized semantic fact stored inline on `RowWorkBufs` for simple clauses.
pub(super) struct DirectFactEntry {
    /// Capture slot index.
    pub(super) slot: Count,
    /// Materialized syntax property.
    pub(super) prop: SyntaxProperty,
    /// Owned property value stored inline without heap `Rc` wrapping.
    pub(super) val: SyntaxValue,
}

/// Borrowed view over either zero-`Rc` inline simple-clause facts or `Rc`-shared expanded-row facts.
#[derive(Clone, Copy)]
pub(super) enum FactView<'a> {
    /// Inline per-hit facts owned by `RowWorkBufs::direct_facts` (zero heap allocation per fact).
    Direct(&'a [DirectFactEntry]),
    /// Shared facts owned by expanded `FactRow::facts`.
    Shared(&'a [FactEntry]),
}

/// Materialized semantic fact for one `(slot, property)` pair.
pub(super) struct FactEntry {
    /// Capture slot index.
    pub(super) slot: Count,
    /// Materialized syntax property.
    pub(super) prop: SyntaxProperty,
    /// Shared materialized property value (O(1) refcount share across expanded rows).
    pub(super) val: Rc<SyntaxValue>,
}

impl FactEntry {
    /// Share this materialized fact entry with an expanded row in O(1) without deep cloning.
    #[inline]
    pub(super) fn share(&self) -> Self {
        Self {
            slot: self.slot,
            prop: self.prop,
            val: Rc::clone(&self.val),
        }
    }
}

/// One surviving structural hit together with its materialized facts.
pub(super) struct FactRow<N> {
    /// Captured slot bindings for the hit.
    pub(super) bindings: Vec<BoundSlot<N>>,
    /// Lazy syntax facts materialized for this row.
    pub(super) facts: Vec<FactEntry>,
    /// Shared precomputed `ancestor_count` results per slot (O(1) per query and row expansion).
    pub(super) anc_counts: Rc<[SlotAncCount]>,
}

/// Materialized operator token span for one `(slot, MatchProperty::Op)` read.
#[derive(Clone, Copy)]
pub(super) struct OpEntry {
    /// Capture slot index.
    pub(super) slot: Count,
    /// Source byte span of the node's operator token.
    pub(super) span: ByteSpan,
}

/// Borrowed context for evaluating a scalar `where` condition.
pub(super) struct EvalCtx<'a, N> {
    /// Bound capture slots for the candidate row.
    pub(super) bindings: &'a [BoundSlot<N>],
    /// Raw file source bytes.
    pub(super) source: SourceBytes<'a>,
    /// File path and attribute metadata.
    pub(super) file: FileContext<'a>,
    /// Byte offsets of physical line starts when needed.
    pub(super) line_starts: &'a [Count],
    /// Materialized lazy facts for the candidate row.
    pub(super) facts: FactView<'a>,
    /// Materialized operator token spans for the candidate row.
    pub(super) ops: &'a [OpEntry],
    /// Precomputed `ancestor_count` results per slot.
    pub(super) anc_counts: &'a [SlotAncCount],
    /// Clause-level deduplicated `ancestor_count(slot, kinds)` query descriptors.
    pub(super) anc_count_queries: &'a [AncCountQuery],
    /// Precomputed `ChildCount` results in expression traversal order.
    pub(super) child_counts: &'a [EvalInt],
    /// Precomputed classic integer window aggregate for the condition.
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
    /// No prior elements have been observed yet.
    Unset,
    /// Maximum value seen strictly before the current element.
    Max(EvalInt),
}

/// Which end of a byte slice to strip.
#[derive(Clone, Copy)]
pub(super) enum AffixSide {
    /// Strip from the leading prefix of the byte slice.
    Prefix,
    /// Strip from the trailing suffix of the byte slice.
    Suffix,
}

/// Binary integer arithmetic operator.
#[derive(Clone, Copy)]
pub(super) enum ArithOp {
    /// Checked addition.
    Add,
    /// Checked subtraction.
    Sub,
}

/// Outcome of classifying one projected hit against extent and policy state.
pub(super) enum RecordAction<'a, N> {
    /// Finding was already recorded, excluded, or skipped.
    Done,
    /// Finding requires scoped attribute directive evaluation.
    CheckSuppress {
        /// Pre-split trimmed target diagnostic names from `CompiledPolicy::SuppressAttributes`.
        targets: &'a [Box<str>],
        /// Scope anchor (`Finding` or enclosing `Binding(slot)`).
        owner: PolicyScope,
        /// Candidate finding to publish if not suppressed.
        cand: PublishedHit<N>,
    },
}

/// Precomputed window aggregate bound to its owning condition.
#[derive(Clone, Copy)]
pub(super) struct WindowValue<'a> {
    /// Condition referencing this window aggregate.
    pub(super) cond: &'a CompiledCondition,
    /// Precomputed aggregate integer result.
    pub(super) value: Result<EvalInt, EvalReject>,
}

/// Preorder sort key ordering rows by ascending start offset and descending end offset.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct PreorderKey {
    /// Start byte offset of slot 0.
    pub(super) start: Offset,
    /// Bitwise-inverted end offset so wider spans precede narrower ones at the same start.
    pub(super) inv_end: Offset,
}

/// Projection required by a deferred sink. Extraction always needs the full row.
pub(super) enum DeferredOutput<N> {
    /// Expanded or extracted row.
    Row(FactRow<N>),
    /// A single observable binding, with its original identity.
    Anchor(BoundSlot<N>),
}

/// A sole prior-count test partitions on its fact and discards just the
/// first occurrence in file order. Other windows require the ordered rows.
pub(super) enum FilePartition<N> {
    /// Expressions consuming complete rows.
    Ordered(Vec<FactRow<N>>),
    /// First occurrence by key and all confirmed repeats.
    Repeated(RepeatedFacts<N>),
}

/// Stable file order includes the arrival ordinal for tied spans.
pub(super) struct Occurrence<N> {
    /// The only binding needed after the window.
    pub(super) anchor: BoundSlot<N>,
    /// Order across all input chunks for the clause.
    pub(super) seq: Count,
}

/// The earliest anchor is withheld even when a later chunk reaches an
/// earlier source location. Repeats retain no facts, strings, or row vectors.
pub(super) struct RepeatedFacts<N> {
    /// One outstanding minimum per distinct value.
    pub(super) first: FxHashMap<PartitionKey, Occurrence<N>>,
    /// All rows that already have a predecessor.
    pub(super) kept: Vec<Occurrence<N>>,
}
