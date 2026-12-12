//! Immutable compiled syntax prefix program types shared across workers.

use crate::compare::concepts::glob_pattern::types::TextGlobProgram;
use crate::compare::types::LiteralWord;
use crate::prepare::concepts::steps::types::RelationInput;
use ryo_table::{CellKind, CellWord};
use ryo_tree::Presence;

/// Dense identifier of one deduplicated [`PrefixMatcher`] inside a [`SyntaxPrefixProgram`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct PrefixMatcherId(pub(crate) u32);

/// Dense identifier of one deduplicated [`BytePredicate`] inside a [`SyntaxPrefixProgram`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct PrefixPredicateId(pub u32);

/// CSR offset into [`SyntaxPrefixProgram::kind_entries`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct PrefixDispatchOffset(pub u32);

/// Deterministic content fingerprint identifying a compiled [`SyntaxPrefixProgram`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct PrefixFingerprint(pub u64);

/// Physical column of `TreeForm::Elements` (`syntax-tree`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum PrefixPhysicalCol {
    /// Column 0: element `Position` (`CellKind::Node`).
    Id,
    /// Column 1: grammar kind symbol (`CellKind::Symbol`).
    Kind,
    /// Column 2: token text symbol (`CellKind::Symbol`).
    Text,
    /// Column 3: open file word (`CellKind::File`).
    File,
    /// Column 4: packed start/end byte span (`CellKind::Span`).
    Span,
}

/// Output column recipe for lazily materializing a prefix-matched plan node.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum PrefixOutCol {
    /// Read a native column from the matched tree element at `Position`.
    Tree(PrefixPhysicalCol),
    /// Emit a constant cell word from the prepared plan.
    Const(CellKind, CellWord),
}

/// Whether lazy materialization must deduplicate projected rows in encounter order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PrefixDedup {
    /// Rows are already distinct (e.g. `Id` is projected or multiplicity is `All`).
    None,
    /// Deduplicate output rows in first-occurrence order (`Project` / `Select(Distinct)` without `Id`).
    Distinct,
}

/// How a prefix-matched plan node is materialized when its matcher produces hits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PrefixMaterializeMode {
    /// Materialize directly from prefix scratch hits into the node's colored frame slot.
    Direct,
    /// Short-circuit to `Empty` on zero hits; delegate non-empty execution to `RunService`.
    Fallback,
}

/// Owned UTF-8 byte sequence stored inside deduplicated [`BytePredicate`]s.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct PrefixPatternBytes(pub(crate) Box<[u8]>);

/// Deduplicated byte-slice predicate evaluated directly over UTF-8 source or decoded token bytes.
#[derive(Clone, Debug)]
pub(crate) enum BytePredicate {
    /// Exact byte equality (`text = "lit"`).
    Eq(PrefixPatternBytes),
    /// Exact byte inequality (`text != "lit"`).
    Ne(PrefixPatternBytes),
    /// Sorted unique byte-slice membership (`text in [...]`).
    InSet(Box<[PrefixPatternBytes]>),
    /// Negated sorted unique byte-slice membership (`text not in [...]`).
    NotInSet(Box<[PrefixPatternBytes]>),
    /// Byte prefix test (`starts_with(text, "lit")`).
    StartsWith(PrefixPatternBytes),
    /// Byte suffix test (`ends_with(text, "lit")`).
    EndsWith(PrefixPatternBytes),
    /// Compiled byte regular expression (`matches(text, "re")` or `source-matches`).
    Regex(regex::bytes::Regex),
    /// Compiled glob disjunction (`glob_any(text, [...])`).
    Glob(TextGlobProgram),
}

/// Atomic predicate evaluated against one tree element during the single-pass prefix scan.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum PrefixAtom {
    /// Positive byte predicate over element `text` bytes.
    Text(PrefixPredicateId),
    /// Negated byte predicate over element `text` bytes.
    NotText(PrefixPredicateId),
    /// Existential `source-matches` regex over raw `&source[span.start..span.end]`.
    SpanRegex(PrefixPredicateId),
    /// Exact kind-word equality (used inside disjunctions).
    KindEq(LiteralWord),
    /// Exact kind-word inequality.
    KindNe(LiteralWord),
    /// Sorted unique kind-word membership.
    KindIn(Box<[LiteralWord]>),
    /// Negated sorted unique kind-word membership.
    KindNotIn(Box<[LiteralWord]>),
}

/// General boolean filter tree used when a prefix condition contains disjunctions or nested negations.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum PrefixExpr {
    /// Leaf predicate atom.
    Atom(PrefixAtom),
    /// Logical negation.
    Not(Box<PrefixExpr>),
    /// Logical conjunction.
    And(Box<[PrefixExpr]>),
    /// Logical disjunction.
    Or(Box<[PrefixExpr]>),
}

/// Compiled element filter for one [`PrefixMatcher`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum PrefixCondition {
    /// Pure kind-only filter (every element of the required kinds matches).
    Always,
    /// Flat conjunction of atomic predicates (fast path with zero recursion).
    All(Box<[PrefixAtom]>),
    /// Arbitrary boolean combination of atomic predicates.
    Tree(PrefixExpr),
}

/// Text and span inspection requirements extracted from a [`PrefixCondition`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ConditionNeeds {
    /// Whether the condition inspects element `text` bytes.
    pub text: Presence,
    /// Whether the condition inspects raw `span` bytes (`SourceMatches`).
    pub span: Presence,
}

/// One deduplicated kind-dispatched syntax prefix filter compiled from `BoundGraph`.
#[derive(Clone, Debug)]
pub(crate) struct PrefixMatcher {
    /// Native tree relation input (`syntax-tree`) feeding this prefix chain.
    pub relation: RelationInput,
    /// Sorted unique dictionary kind words enabling CSR kind dispatch (non-empty).
    pub required_kinds: Box<[LiteralWord]>,
    /// Compiled filter evaluated against candidate elements of `required_kinds`.
    pub condition: PrefixCondition,
    /// Whether the underlying base tree projection reads column 2 (`text`), requiring span validation.
    pub reads_base_text: Presence,
    /// Whether `condition` inspects element `text` bytes.
    pub needs_text: Presence,
    /// Whether `condition` inspects raw source `span` bytes (`SourceMatches`).
    pub needs_span: Presence,
}

/// Per-node lazy materialization recipe pointing to a deduplicated [`PrefixMatcher`].
#[derive(Clone, Debug)]
pub(crate) struct PrefixNodeBinding {
    /// Deduplicated matcher producing hit positions for this node.
    pub matcher: PrefixMatcherId,
    /// Output columns in physical table order.
    pub output: Box<[PrefixOutCol]>,
    /// Whether lazy materialization must deduplicate projected rows.
    pub dedup: PrefixDedup,
    /// Whether non-empty hits materialize directly or delegate to `RunService`.
    pub mode: PrefixMaterializeMode,
}

/// Immutable CSR syntax prefix program attached to a [`crate::PreparedProgram`].
#[derive(Default, Debug)]
pub(crate) struct SyntaxPrefixProgram {
    /// Deterministic fingerprint over compiled matchers and node mappings.
    pub fingerprint: PrefixFingerprint,
    /// Snapshot of `kind_words` used to pre-build `kind_offsets` / `kind_entries` at prepare time.
    pub kind_words_snapshot: Box<[LiteralWord]>,
    /// CSR offsets indexed by `u16 KindBits` (`len == kind_count + 1` when pre-built, else empty).
    pub kind_offsets: Box<[PrefixDispatchOffset]>,
    /// Flat CSR matcher entries sliced by `kind_offsets[code]..kind_offsets[code + 1]`.
    pub kind_entries: Box<[PrefixMatcherId]>,
    /// Deduplicated byte predicates referenced by `matchers`.
    pub predicates: Box<[BytePredicate]>,
    /// Deduplicated kind-dispatched matchers.
    pub matchers: Box<[PrefixMatcher]>,
    /// Dense per-`PlanNodeId` binding table (`None` for non-prefix nodes).
    pub node_to_binding: Box<[Option<PrefixNodeBinding>]>,
    /// Dense per-`PlanNodeId` matcher lookup table (`None` for non-prefix nodes).
    pub node_to_matcher: Box<[Option<PrefixMatcherId>]>,
}
