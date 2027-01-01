//! Passive value types, keys, and leaf data records for `evaluator`.

use crate::compare::schema::{EvalCell, ExtractedRow};
use crate::direct_match::concepts::matched_hits::schema::HitHeader;
use crate::direct_match::concepts::program_ir::schema::{AncCountQuery, CompiledPolicy};
use crate::direct_match::concepts::vm_ir::schema::{ClauseId, CompiledRegex, SourceBytes};
use crate::direct_match::schema::{
    BoundSlot, CompiledCondition, DirectHit, NodeIdentity, RuleOrdinal,
};
use compact_str::CompactString;
use rustc_hash::FxHashSet;
use ryo_language::walk::concepts::syntax_stream::schema::{
    ExpressionKey, FloatPrecision, RawComment, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree::schema::DirectiveEffect;
use ryo_language::{ByteSpan, Flag, Offset, SyntaxProperty};
use ryo_plan::pattern_plan::types::{MatchValue, PolicyScope, Series};
use ryo_relations::table::types::Count;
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

/// Typed shared immutable byte slice for window scalars.
#[repr(transparent)]
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct SharedBytes(pub(super) Rc<[u8]>);

/// Typed borrowed float key bytes for canonical scalar comparison.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct EvalFloatKey<'a>(pub(super) &'a [u8]);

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
pub(super) struct RuleDirectiveTarget<'a>(pub(super) &'a [u8]);

/// Transparent span width in bytes (`scope.end - scope.start`).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct SpanWidth(pub(super) u32);

/// Transparent single byte needle.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct EvalByteNeedle(pub(super) u8);

/// Transparent inline regex slot index inside `CompiledCondition::expr_regexes`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct RegexSlotIndex(pub(super) usize);

/// Transparent tuple element count for `EvalFrame::Tuple`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct TupleArity(pub(super) usize);

/// Transparent live inline stack depth (`<= INLINE_VALUES_CAP`).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct InlineStackLen(pub(super) usize);

/// Transparent monotonic sequence number for grouped rows.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct GroupSeq(pub(super) usize);

/// Transparent dense directive target ordinal.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct TargetOrdinal(pub(super) usize);

/// Transparent sweep-line coordinate for 1D interval tables.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct SweepCoord(pub(super) u64);

/// Transparent CSR segment index / slice bound.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct SegmentIndex(pub(super) usize);

/// Transparent line cursor index.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct LineCursor(pub(super) usize);

/// Transparent comment cursor index.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct DirectiveCommentCursor(pub(super) usize);

/// Transparent logical line count.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct LogicalLineCount(pub(super) usize);

/// Transparent hit buffer length / prefix watermark.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct HitBufferLen(pub(super) usize);

/// Transparent CFG hit-priority rank (`0` = CFG clause, `1` = non-CFG clause).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct CfgRank(pub(super) u8);

/// Transparent stream `or`-group ordinal.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct StreamGroupOrdinal(pub(super) usize);

/// Transparent `u32` byte offset wrapper for checked conversions.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct RawOffsetU32(pub(super) u32);

/// Transparent `usize` byte offset wrapper for checked conversions.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct RawOffsetUsize(pub(super) usize);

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
    /// Compiled contract invariant failed (e.g. missing `AncCountQuery` evidence); must surface `WalkError::Library`.
    LibraryFault,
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

/// Outcome of attempting direct 1-level compound evaluation without frame/value stacks.
pub(super) enum ShallowEval<'a> {
    /// Expression was 1-level shallow and evaluated directly.
    Hit(Scalar<'a>),
    /// Expression has nesting depth >= 2 and requires iterative stack evaluation.
    Deep,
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
    /// Count all regex matches using compiled regex `rx_idx`.
    CountMatches(RegexSlotIndex),
    /// Count distinct regex matches using compiled regex `rx_idx`.
    DistinctMatches(RegexSlotIndex),
    /// Strip a literal affix from the top byte scalar.
    StripAffix(SourceBytes<'a>, AffixSide),
    /// Concatenate the top two byte scalars (`lhs` below `rhs`).
    Concat,
    /// Apply checked integer arithmetic to the top two numeric scalars.
    Arith(ArithOp),
    /// Encode the top `count` scalars into one canonical tuple byte scalar.
    Tuple(TupleArity),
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
    pub(super) target_id: TargetOrdinal,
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
    pub(super) target_id: TargetOrdinal,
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

/// Half-open `[start, end)` range inside a flat CSR array.
#[derive(Clone, Copy)]
pub(super) struct SliceRange {
    /// Inclusive start index.
    pub(super) start: SegmentIndex,
    /// Exclusive end index.
    pub(super) end: SegmentIndex,
}

/// One tagged overlap start offset awaiting CSR segment-tree construction.
#[derive(Clone, Copy)]
pub(super) struct StartMinEntry {
    /// Dense target ordinal.
    pub(super) target_id: TargetOrdinal,
    /// Range start byte offset.
    pub(super) start: Offset,
    /// Source-order directive index.
    pub(super) dir_idx: Count,
}

/// Non-dominated `RangeSpanScope::Contain` interval in strictly increasing `(end, dir_idx)` order.
#[derive(Clone, Copy)]
pub(super) struct ContainEntry {
    /// Inclusive range start offset (non-decreasing across entries).
    pub(super) start: Offset,
    /// Exclusive range end offset (strictly increasing across entries).
    pub(super) end: Offset,
    /// Source-order directive index in `parsed` (strictly increasing across entries).
    pub(super) dir_idx: Count,
}

/// One tagged `Contain` interval awaiting CSR dominance pruning.
#[derive(Clone, Copy)]
pub(super) struct TaggedContainEntry {
    /// Dense target ordinal.
    pub(super) target_id: TargetOrdinal,
    /// Containment range payload.
    pub(super) entry: ContainEntry,
}

/// Composite lookup key `(target_id, line)` for O(1) inline line-scoped directive lookup.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct TargetLineKey {
    /// Dense target ordinal.
    pub(super) target_id: TargetOrdinal,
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

/// Position and standalone classification of one matched directive comment.
pub(super) struct MatchedComment<'src, 'ctx> {
    /// Comment token span and body span.
    pub(super) comment: &'ctx RawComment,
    /// Zero-based physical line of the comment start.
    pub(super) line: Count,
    /// Standalone indentation classification on the physical line.
    pub(super) standalone: StandaloneIndent<'src>,
}

/// Indentation observed on the nearest preceding or following non-comment code line.
pub(super) enum AdjacentIndent<'a> {
    /// No adjacent code line existed in the searched direction.
    Absent,
    /// Leading horizontal indentation prefix of the adjacent code line.
    Indent(SourceBytes<'a>),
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

/// Precomputed position of the target capture slot inside `FactRow::bindings`.
#[derive(Clone, Copy)]
pub(super) enum BindingSlotPos {
    /// Target slot does not appear in `bindings`.
    Absent,
    /// Zero-based index inside `bindings`.
    At(Count),
}

/// Upfront capacity estimate for condition-free simple hits.
#[derive(Clone, Copy)]
pub(super) struct SimpleCapEstimate {
    /// Estimated unconditional published hits.
    pub(super) published: Count,
    /// Estimated comment-governed hits.
    pub(super) governed: Count,
}

/// Half-open index range into the per-row stream-slot value buffer for one condition.
#[derive(Clone, Copy)]
pub(super) struct CondSlotRange {
    /// Inclusive starting index.
    pub(super) start: Count,
    /// Exclusive ending index.
    pub(super) end: Count,
}

/// Borrowed clause context shared across stream and group-window evaluations.
#[derive(Clone, Copy)]
pub(super) struct StreamEnv<'a> {
    /// Clause-level deduplicated `ancestor_count(slot, kinds)` query descriptors.
    pub(super) anc_count_queries: &'a [AncCountQuery],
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

/// Worklist item tracking whether a subexpression lies on the top-level `Add`/`Subtract` spine.
pub(super) enum ClassicWinWalk<'a> {
    /// Directly reachable along top-level `Add`/`Subtract` nodes.
    OnSpine(&'a MatchValue),
    /// Inside a non-additive wrapper where any group-window node disqualifies the classic fast path.
    Disallowed(&'a MatchValue),
}

/// Ranked hit header entry used for stable CFG-first partitioning.
#[derive(Clone, Copy)]
pub(super) struct CfgRankedHeader {
    /// Priority rank (`0` = CFG, `1` = non-CFG).
    pub(super) rank: CfgRank,
    /// Original header index preserving stability.
    pub(super) idx: Count,
    /// Hit header payload.
    pub(super) header: HitHeader,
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

/// Pending stream slot specification awaiting initialization against `rows`.
#[derive(Clone, Copy)]
pub(super) struct PendingStreamSlot<'a> {
    /// Stream operator kind.
    pub(super) kind: PendingSlotKind,
    /// Inner expression evaluated per row.
    pub(super) inner: &'a MatchValue,
    /// Inline regex table for `inner`.
    pub(super) expr_regexes: &'a [CompiledRegex],
    /// Starting regex cursor offset for `inner`.
    pub(super) rx_offset: Count,
}

/// One compiled `or`-group branch tagged with its owning group ordinal.
#[derive(Clone, Copy)]
pub(super) struct CompiledStreamBranch {
    /// Owning stream `or`-group ordinal.
    pub(super) group_id: StreamGroupOrdinal,
    /// Slice range of conditions in `CompiledStreamSlots::conds`.
    pub(super) conds: SliceRange,
}

/// One compiled stream condition paired with its slot range.
#[derive(Clone, Copy)]
pub(super) struct CompiledStreamCond<'a> {
    /// Compiled condition reference.
    pub(super) cond: &'a CompiledCondition,
    /// Slice range inside `row_vals`.
    pub(super) range: CondSlotRange,
}

/// Outcome of projecting one Stage-1 extraction row.
pub(super) enum ProjectedExtractRow {
    /// At least one column evaluated to absent; skip this row.
    Skip,
    /// All columns evaluated cleanly into a typed `ExtractedRow`.
    Row(ExtractedRow),
}

/// Borrowed view over either a contiguous binding slice or an `Rc`-shared base with one inline override.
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

/// Discovered window series during classic integer-window classification.
pub(super) enum ClassicWindowSeries<'a> {
    /// No window aggregate has been encountered yet.
    Absent,
    /// Exactly one window aggregate series has been encountered so far.
    Found(&'a Series),
}
