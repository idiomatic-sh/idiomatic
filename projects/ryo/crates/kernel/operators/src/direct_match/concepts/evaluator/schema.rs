//! Passive value types, keys, and leaf data records for `evaluator`.

use crate::compare::schema::{EvalCell, ExtractedRow};
use crate::direct_match::concepts::program_ir::schema::CompiledPolicy;
use crate::direct_match::concepts::vm_ir::schema::{ClauseId, CompiledRegex, SourceBytes};
use crate::direct_match::schema::{
    BoundSlot, CompiledCondition, DirectHit, NodeIdentity, RuleOrdinal,
};
use rustc_hash::FxHashSet;
use ryo_language::walk::concepts::syntax_stream::schema::{
    ExpressionKey, FloatPrecision, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree::schema::DirectiveEffect;
use ryo_language::{ByteSpan, Flag, Offset, SyntaxProperty};
use ryo_plan::pattern_plan::types::{MatchValue, PolicyScope, Series};
use ryo_relations::table::types::Count;
use std::rc::Rc;

/// Typed scalar integer produced during condition and window evaluation.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct EvalInt(pub(super) i64);

/// Typed borrowed byte slice for scalar condition values.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct EvalBytes<'a>(pub(super) &'a [u8]);

/// Typed shared immutable byte slice for window scalars.
#[repr(transparent)]
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct SharedBytes(pub(super) Rc<[u8]>);

/// Half-open `[start, end)` index range into a flat buffer, pool, or CSR slice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct IdxRange {
    /// Inclusive start index.
    pub(super) start: Count,
    /// Exclusive end index.
    pub(super) end: Count,
}

/// Index into the per-file flat `fact_pool`, or `FACT_HEAD_EMPTY_RAW` for an empty chain.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct FactHead(pub(super) u32);

/// Zero-based position inside a base binding slice replaced by a pooled overlay slot.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct OverlayIdx(pub(super) u16);

/// Number of bound capture slots stored in one pooled binding slice.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PoolSlotCount(pub(super) u16);

/// Index of a single entry stored inside a per-file flat pool (`binding_pool` or `anc_pool`).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct PoolSlotIdx(pub(super) u32);

/// Compact 8-byte half-open `[start, end)` range into a per-file flat pool (`binding_pool` or `anc_pool`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PoolRange {
    /// Inclusive start index inside the flat pool.
    pub(super) start: PoolSlotIdx,
    /// Exclusive end index inside the flat pool.
    pub(super) end: PoolSlotIdx,
}

/// Snapshot of flat pool lengths enabling O(1) rollback after non-deferred hits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PoolMark {
    /// Saved `fact_pool` length.
    pub(super) facts: Count,
    /// Saved `binding_pool` length.
    pub(super) bindings: Count,
    /// Saved `anc_pool` length.
    pub(super) ancs: Count,
}

/// Outcome of evaluating a non-expanding `RowStrategy::Scalar` clause on one hit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SimpleClauseOutcome {
    /// At least one condition or `or` group rejected the hit.
    Reject,
    /// All conditions held; carries the head of materialized facts in `fact_pool`.
    Accept(FactHead),
}

/// Typed borrowed byte slice key for distinct regex match sets.
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct MatchSlice<'a>(pub(super) &'a [u8]);

/// Typed borrowed directive rule-name target key.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct RuleDirectiveTarget<'a>(pub(super) &'a [u8]);

/// Transparent span width in bytes (`scope.end - scope.start`).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct SpanWidth(pub(super) u32);

/// Transparent single byte needle.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct EvalByteNeedle(pub(super) u8);

/// Transparent sweep-line coordinate for 1D interval tables.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct SweepCoord(pub(super) u64);

/// Transparent hit buffer length / prefix watermark.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct HitBufferLen(pub(super) usize);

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

/// Outcome of evaluating scoped attribute directives against a candidate finding.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum AttributeDecision {
    /// Publish the finding.
    Publish,
    /// Suppress the finding.
    Suppress,
}

/// Innermost enclosing scoped directive matching one target category.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum NearestDirective {
    /// No enclosing directive matched.
    Absent,
    /// Innermost enclosing matching directive with span width and effect.
    Found {
        /// Span width (`scope.end - scope.start`) of the enclosing directive.
        width: SpanWidth,
        /// Declared effect (`Suppress`, `Warn`, or `Deny`).
        effect: DirectiveEffect,
    },
}

/// Compact structural anchor stored inside `PublishedHit`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum HitAnchor<N> {
    /// Bound directly to an AST node handle.
    Node(N),
    /// Bound to a lexical token owned by AST node `N`.
    Token(N),
    /// Bound to a synthetic leaf span (regex capture, file, or line).
    Leaf,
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

/// Effective block-disable scope decision derived from surrounding code indentation.
#[derive(Clone, Copy)]
pub(super) enum DisableIndent<'a> {
    /// Comment indentation violates surrounding block indentation rules.
    Invalid,
    /// Valid block-disable governed by the returned effective indentation prefix.
    Valid(SourceBytes<'a>),
}

/// Condition evaluation rejection reason.
#[derive(Clone, Copy)]
pub(super) enum EvalReject {
    /// An operand or fact was absent or overflowed.
    Undefined,
    /// Operands evaluated cleanly, but the predicate did not hold.
    Mismatch,
    /// Compiled contract invariant failed; must surface `WalkError::Library`.
    LibraryFault,
}

/// Evaluated scalar value in a `where` condition.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Scalar<'a> {
    /// Signed 64-bit integer scalar.
    Number(EvalInt),
    /// Borrowed byte slice scalar.
    Bytes(EvalBytes<'a>),
    /// Structural expression comparison key.
    Expression(&'a ExpressionKey),
    /// Canonical floating-point ordering key paired with precision metadata.
    Float(EvalBytes<'a>, &'a FloatPrecision),
}

/// Stack value held during iterative post-order reduction (zero heap allocations at any depth).
#[derive(Clone, Copy, Debug)]
pub(super) enum StackVal<'a> {
    /// Signed 64-bit integer scalar.
    Number(EvalInt),
    /// Borrowed source or literal byte slice.
    Borrowed(EvalBytes<'a>),
    /// Byte slice stored inside the evaluator's reusable `EvalByteBuf`.
    Scratch(IdxRange),
    /// Structural expression comparison key.
    Expression(&'a ExpressionKey),
    /// Canonical floating-point ordering key paired with precision metadata.
    Float(EvalBytes<'a>, &'a FloatPrecision),
}

/// Zero-`Rc` materialized semantic fact stored inline in `fact_pool` or lexical facts.
pub(super) struct DirectFactEntry {
    /// Capture slot index.
    pub(super) direct_slot: Count,
    /// Materialized syntax property.
    pub(super) direct_prop: SyntaxProperty,
    /// Owned property value stored inline without heap `Rc` wrapping.
    pub(super) direct_val: SyntaxValue,
}

/// Materialized operator token span for one `(slot, MatchProperty::Op)` read.
#[derive(Clone, Copy)]
pub(super) struct OpEntry {
    /// Capture slot index.
    pub(super) slot: Count,
    /// Source byte span of the node's operator token.
    pub(super) span: ByteSpan,
}

/// Outcome of projecting a matched clause's bindings into a `PublishedHit`.
pub(super) enum EvalProjectedHit<N> {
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
        /// Policy carrying pre-split target diagnostic names.
        policy: &'a CompiledPolicy,
        /// Scope anchor (`Finding` or enclosing `Binding(slot)`).
        owner: PolicyScope,
        /// Candidate finding to publish if not suppressed.
        cand: PublishedHit<N>,
    },
}

/// Preorder sort key ordering rows by ascending start offset and descending end offset.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct PreorderKey {
    /// Start byte offset of slot 0.
    pub(super) start: Offset,
    /// Bitwise-inverted end offset so wider spans precede narrower ones at the same start.
    pub(super) inv_end: Offset,
}

/// Post-order stack frame for iterative compound `MatchValue` evaluation (zero recursion).
pub(super) enum EvalFrame<'a> {
    /// Evaluate `expr` and push its resulting scalar onto the value stack.
    Eval(&'a MatchValue),
    /// Lowercase the top byte scalar.
    Lower,
    /// Compute natural-sort key of the top byte scalar.
    NaturalKey,
    /// Compute Unicode character length of the top byte scalar.
    CharLen,
    /// Count all regex matches using compiled regex index.
    CountMatches(Count),
    /// Count distinct regex matches using compiled regex index.
    DistinctMatches(Count),
    /// Strip a literal affix from the top byte scalar.
    StripAffix(SourceBytes<'a>, AffixSide),
    /// Concatenate the top two byte scalars (`lhs` below `rhs`).
    Concat,
    /// Apply checked integer arithmetic to the top two numeric scalars.
    Arith(ArithOp),
    /// Encode the top `count` scalars into one canonical tuple byte scalar.
    Tuple(Count),
}

/// One unused or duplicate audited directive span bound to its audit request ordinal.
#[derive(Clone, Copy)]
pub(super) struct AuditSpanHit {
    /// Index inside `OutState::audits` / `audit_clauses`.
    pub(super) audit_idx: Count,
    /// Diagnostic span of the unused/duplicate directive.
    pub(super) span: EvalSpanKey,
}

/// Outcome of the canonical shared comment-directive suppression and audit evaluation pass.
pub(super) struct AuditedDirectiveOutcome {
    /// Per-governed-hit mask aligned 1:1 with the input `governed` slice (`Flag::Raised` = publish).
    pub(super) keep_governed: Vec<Flag>,
    /// Unused/duplicate directive spans emitted for `AuditComments` clauses.
    pub(super) audit_spans: Vec<AuditSpanHit>,
}

/// Direct O(1) lookup outcome for a named code slot inside `AuditedDirective::codes`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum CodeSlotLookup {
    /// Named rule code does not appear in that directive.
    Absent,
    /// Zero-based index of the code entry inside `AuditedDirective::codes`.
    At(Count),
}

/// Half-open `[start, end_excl)` interval tagged with its target slot and directive index.
#[derive(Clone, Copy)]
pub(super) struct TaggedInterval {
    /// Dense target ordinal in `AuditDirectiveIndex`.
    pub(super) target_id: Count,
    /// Inclusive start coordinate.
    pub(super) start: SweepCoord,
    /// Exclusive end coordinate.
    pub(super) end_excl: SweepCoord,
    /// Source-order directive index in `parsed`.
    pub(super) dir_idx: Count,
}

/// Sweep-line endpoint transition kind (`Remove` sorts before `Insert` at equal coordinates).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum SweepOp {
    /// Leave an active interval at its exclusive end coordinate.
    Remove,
    /// Enter an active interval at its inclusive start coordinate.
    Insert,
}

/// Sorted sweep-line endpoint event partitioned by `target_id`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct SweepEvent {
    /// Dense target ordinal.
    pub(super) target_id: Count,
    /// Event coordinate.
    pub(super) coord: SweepCoord,
    /// Transition kind.
    pub(super) op: SweepOp,
    /// Source-order directive index in `parsed`.
    pub(super) dir_idx: Count,
}

/// Disjoint half-open segment `[start, end_excl)` recording the minimum covering directive index.
#[derive(Clone, Copy)]
pub(super) struct MinSegment {
    /// Inclusive start coordinate.
    pub(super) start: SweepCoord,
    /// Exclusive end coordinate.
    pub(super) end_excl: SweepCoord,
    /// Minimum directive index active throughout `[start, end_excl)`.
    pub(super) min_dir: Count,
}

/// One tagged overlap start offset awaiting CSR segment-tree construction.
#[derive(Clone, Copy)]
pub(super) struct StartMinEntry {
    /// Dense target ordinal.
    pub(super) target_id: Count,
    /// Range start byte offset.
    pub(super) start: Offset,
    /// Source-order directive index.
    pub(super) dir_idx: Count,
}

/// Non-dominated `RangeSpanScope::Contain` interval in strictly increasing `(end, dir_idx)` order.
#[derive(Clone, Copy)]
pub(super) struct ContainEntry {
    /// Inclusive range start offset.
    pub(super) start: Offset,
    /// Exclusive range end offset.
    pub(super) end: Offset,
    /// Source-order directive index in `parsed`.
    pub(super) dir_idx: Count,
}

/// One tagged `Contain` interval awaiting CSR dominance pruning.
#[derive(Clone, Copy)]
pub(super) struct TaggedContainEntry {
    /// Dense target ordinal.
    pub(super) target_id: Count,
    /// Containment range payload.
    pub(super) entry: ContainEntry,
}

/// Composite lookup key `(target_id, line)` for O(1) inline line-scoped directive lookup.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct TargetLineKey {
    /// Dense target ordinal.
    pub(super) target_id: Count,
    /// Zero-based physical line number.
    pub(super) line: Count,
}

/// Composite lookup key `(dir_idx, code)` for O(1) code slot lookup.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct DirCodeKey<'a> {
    /// Directive ordinal in `parsed`.
    pub(super) dir_idx: Count,
    /// Named rule code target bytes.
    pub(super) code: RuleDirectiveTarget<'a>,
}

/// Parsed relative line range from a numeric `lines` directive argument.
pub(super) enum ParsedLinesScope {
    /// Directive argument could not be parsed or targeted a negative line index.
    Skip,
    /// Valid inclusive zero-based line range.
    Range {
        /// First suppressed line index.
        start: Count,
        /// Last suppressed line index.
        end: Count,
    },
}

/// Outcome of evaluating one Stage-1 extraction column.
pub(super) enum ExtractCellOutcome {
    /// Column value was absent or undefined; skip this row.
    Absent,
    /// Column produced one typed `EvalCell`.
    Cell(EvalCell),
}

/// Deduplication key `(rule, span)` for audited extraction rows.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct AuditRuleSpanKey {
    /// Rule ordinal reporting the unused directive.
    pub(super) rule: RuleOrdinal,
    /// Directive span.
    pub(super) span: EvalSpanKey,
}

/// Outcome of looking up one capture slot inside a `BoundSlot` slice.
#[derive(Clone, Copy)]
pub(super) enum BoundLookup<N> {
    /// Capture slot was not bound on this row.
    Absent,
    /// Bound capture slot entry.
    Found(BoundSlot<N>),
}

/// Precomputed position of the target capture slot inside `RowBindings`.
#[derive(Clone, Copy)]
pub(super) enum BindingSlotPos {
    /// Target slot does not appear in `bindings`.
    Absent,
    /// Zero-based index inside `bindings`.
    At(Count),
}

/// Post-order evaluation step for iterative `eval_series` (zero recursion).
pub(super) enum SeriesStep<'a> {
    /// Evaluate `series` and push its vector of values onto `buf`.
    Eval(&'a Series),
    /// Pop `(lhs, rhs)` slices from `buf` and write element-wise checked difference in place.
    CombineDiff,
    /// Pop `(values, keys)` slices from `buf` and write running prior maximum ordered by `keys`.
    CombinePriorMax,
}

/// Ordered `(value, row_idx)` entry for `PriorMax` sweeps.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct SeriesOrderKey {
    /// Ordering key value.
    pub(super) value: EvalInt,
    /// Row index inside the group.
    pub(super) row_idx: Count,
}

/// One group-window aggregate extracted from a condition expression before evaluation.
#[derive(Clone, Copy)]
pub(super) enum GroupWinTask<'a> {
    /// `Maximum(series)` starting at inline regex offset `rx_offset`.
    Max {
        /// Underlying series definition.
        series: &'a Series,
        /// Regex cursor offset at the start of this aggregate.
        rx_offset: Count,
    },
    /// `DistinctCount(series)` starting at inline regex offset `rx_offset`.
    Distinct {
        /// Underlying series definition.
        series: &'a Series,
        /// Regex cursor offset at the start of this aggregate.
        rx_offset: Count,
    },
}

/// Discriminant for a pending stream operator discovered during pure AST collection.
#[derive(Clone, Copy)]
pub(super) enum PendingSlotKind {
    /// `FirstInFile(inner)`.
    First,
    /// `PrevInFile(inner)`.
    Prev,
    /// `PriorCountInFile(inner)`.
    PriorCount,
    /// `CountInFile(inner)`.
    TotalCount,
}

/// Borrowed expression and regex cursor shared by file-stream slot state machines.
#[derive(Clone, Copy)]
pub(super) struct StreamSlotExpr<'a> {
    /// Inner expression evaluated per row.
    pub(super) inner: &'a MatchValue,
    /// Inline regex table for `inner`.
    pub(super) expr_regexes: &'a [CompiledRegex],
    /// Starting regex cursor offset for `inner`.
    pub(super) rx_offset: Count,
}

/// Pending stream slot specification awaiting initialization against `rows`.
#[derive(Clone, Copy)]
pub(super) struct PendingStreamSlot<'a> {
    /// Stream operator kind.
    pub(super) kind: PendingSlotKind,
    /// Inner expression and regex table evaluated per row.
    pub(super) expr: StreamSlotExpr<'a>,
}

/// One compiled `or`-group branch tagged with its owning group ordinal.
#[derive(Clone, Copy)]
pub(super) struct CompiledStreamBranch {
    /// Owning stream `or`-group ordinal.
    pub(super) group_id: Count,
    /// Slice range of conditions in `CompiledStreamSlots::conds`.
    pub(super) conds: IdxRange,
}

/// One compiled stream or group-window condition paired with its slot range.
#[derive(Clone, Copy)]
pub(super) struct CompiledStreamCond<'a> {
    /// Compiled condition reference.
    pub(super) cond: &'a CompiledCondition,
    /// Slice range inside precomputed window values.
    pub(super) range: IdxRange,
}

/// Outcome of projecting one Stage-1 extraction row.
pub(super) enum ProjectedExtractRow {
    /// At least one column evaluated to absent; skip this row.
    Skip,
    /// All columns evaluated cleanly into a typed `ExtractedRow`.
    Row(ExtractedRow),
}

/// Borrowed view over either a contiguous binding slice or a shared pool base with one inline override.
#[derive(Clone, Copy)]
pub(super) enum BindingsView<'a, N> {
    /// Contiguous bindings slice (common path before expansion).
    Slice(&'a [BoundSlot<N>]),
    /// Shared base bindings slice with a single inline overridden slot (zero heap alloc per witness).
    Overlay {
        /// Shared base bindings slice.
        base: &'a [BoundSlot<N>],
        /// Overridden index inside `base`.
        patch_idx: Count,
        /// Replacement binding at `patch_idx`.
        patch: BoundSlot<N>,
    },
}
