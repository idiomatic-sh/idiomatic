//! Immutable compiled syntax prefix program types shared across workers.
use crate::compare::concepts::glob_pattern::types::TextGlobProgram;
use crate::compare::types::{Comparator, LiteralWord};
use crate::operands::types::ExistsMark;
use crate::steps::types::RelationInput;
use regex::bytes::Regex;
use ryo_table::table::types::{CellKind, CellWord};
use ryo_tree::tree_read::types::{KindBits, Presence};
use std::ops::{BitAnd, BitOr, Not};

/// Dense identifier of one deduplicated [`PrefixMatcher`] inside a [`SyntaxPrefixProgram`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PrefixMatcherId(pub(crate) u32);

/// Dense identifier of one deduplicated [`BytePredicate`] inside a [`SyntaxPrefixProgram`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PrefixPredicateId(pub(crate) u32);

/// Dense identifier of one deduplicated constant UTF-8 text literal in `SyntaxPrefixProgram::texts`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PrefixTextId(pub(crate) u32);

/// Index into `TreePattern::child_counts`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ChildCountIdx(pub(crate) u8);

/// Signed 64-bit count literal compared against a fused child-count column.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PatternCountLit(pub(crate) i64);

/// CSR offset into [`SyntaxPrefixProgram::kind_entries`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct PrefixDispatchOffset(pub u32);

/// Deterministic content fingerprint identifying a compiled [`SyntaxPrefixProgram`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct PrefixFingerprint(pub u64);

/// Tree-position register index (`0..MAX_PATTERN_REGS`) inside a compiled prefix pattern.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PrefixReg(pub(crate) u8);

/// Index into [`TreePattern::axes`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct PatternAxisIdx(pub u8);

/// Zero-based sibling ordinal literal compared against `tree.ordinal_of(pos)`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PatternChildOrdinal(pub(crate) u32);

/// Static branching-cost tie-breaker for [`AnchorPlan`] selection (lower is preferred).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct AnchorWeight(pub u8);

/// Physical column read from a matched syntax tree register `Position`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PrefixPhysicalCol {
    /// Column 0 of `Elements` / column 1 of `Edges`: element `Position` (`CellKind::Node`).
    Id,
    /// Column 1 of `Elements`: grammar kind symbol (`CellKind::Symbol`).
    Kind,
    /// Column 2 of `Elements`: token text symbol (`CellKind::Symbol`).
    Text,
    /// Column 3 of `Elements` / column 4 of `Edges`: open file word (`CellKind::File`).
    File,
    /// Column 4 of `Elements`: packed start/end byte span (`CellKind::Span`).
    Span,
    /// Column 2 of `Edges`: child ordinal (`CellKind::Number`).
    Ordinal,
    /// Column 3 of `Edges`: edge field symbol (`CellKind::Symbol`).
    Field,
}

/// Output column recipe for lazily materializing a prefix-matched plan node.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PrefixOutCol {
    /// Read a native column from the emitted tree position at `reg`.
    Tree(PrefixReg, PrefixPhysicalCol),
    /// Emit a constant cell word from the prepared plan.
    Const(CellKind, CellWord),
    /// Emit a constant symbol interned lazily from `SyntaxPrefixProgram::texts`.
    ConstText(PrefixTextId),
    /// Emit the count of direct children of `reg` matching `TreePattern::child_counts``[idx]`.
    ChildCount(PrefixReg, ChildCountIdx),
}

/// Whether lazy materialization must deduplicate projected rows in encounter order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PrefixDedup {
    /// Rows are already distinct (or `Multiplicity::All` requires exact multiplicity).
    None,
    /// Deduplicate output rows in first-occurrence order (`Project` / `Select(Distinct)`).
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
pub struct PrefixPatternBytes(pub(crate) Box<[u8]>);

/// Deduplicated byte-slice predicate evaluated directly over UTF-8 source or decoded token bytes.
#[derive(Clone, Debug)]
pub enum BytePredicate {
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
    Regex(Regex),
    /// Compiled glob disjunction (`glob_any(text, [...])`).
    Glob(TextGlobProgram),
}

/// Atomic predicate evaluated against one tree element during the prefix scan.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum PrefixAtom {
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
pub enum PrefixExpr {
    /// Leaf predicate atom.
    Atom(PrefixAtom),
    /// Logical negation.
    Not(Box<PrefixExpr>),
    /// Logical conjunction.
    And(Box<[PrefixExpr]>),
    /// Logical disjunction.
    Or(Box<[PrefixExpr]>),
}

/// Compiled element filter for one register or single-node matcher.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum PrefixCondition {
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

/// Canonical finite or cofinite predicate over `tree.field_of(pos)` symbol words.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum FieldCondition {
    /// Field must belong to the sorted unique `words` set (`matches_empty` handles `NO_FIELD`).
    Positive {
        /// Sorted unique allowed dictionary field words.
        words: Box<[LiteralWord]>,
        /// Whether `NO_FIELD` / out-of-bounds field codes (empty spelling `""`) satisfy this test.
        matches_empty: Presence,
    },
    /// Field must NOT belong to the sorted unique `words` set (`Negative([])` == `Always`).
    Negative {
        /// Sorted unique excluded dictionary field words.
        words: Box<[LiteralWord]>,
        /// Whether `NO_FIELD` / out-of-bounds field codes (empty spelling `""`) satisfy this test.
        matches_empty: Presence,
    },
}

/// Self-contained filter evaluated on a single tree `Position` inside a [`TreePattern`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct NodeCheck {
    /// Sorted unique allowed kind words (empty means unconstrained kind).
    pub(crate) required_kinds: Box<[LiteralWord]>,
    /// Residual element condition evaluated once `required_kinds` holds.
    pub(crate) condition: PrefixCondition,
    /// Constraint on `tree.field_of(pos)`.
    pub(crate) field: FieldCondition,
    /// Whether `u32::from(pos) != 0 && tree.parent_of(pos) != pos` is required.
    pub(crate) must_have_parent: Presence,
    /// Whether the underlying `Elements` source read column 2 (`text`), requiring span validation.
    pub(crate) reads_base_text: Presence,
    /// Whether `condition` inspects element `text` bytes.
    pub(crate) needs_text: Presence,
    /// Whether `condition` inspects raw source `span` bytes.
    pub(crate) needs_span: Presence,
    /// Optional fused single-node pre-filter matcher seeding this selective register.
    pub(crate) seed: Option<PrefixMatcherId>,
}

/// Axis traversal direction supported by compiled [`TreePattern`]s.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AxisPatternDir {
    /// Direct parent (`parent_of(pos)` when `pos != 0 && parent != pos`).
    Parent,
    /// Direct children (`children_of` / `child_rows`).
    Child,
    /// Transitive ancestors up to root.
    Ancestor,
    /// Closest ancestor admitted by `domain`.
    NearestAncestor,
    /// Immediately following sibling in `children_of(parent)`.
    NextSibling,
    /// Immediately preceding sibling in `children_of(parent)`.
    PreviousSibling,
    /// Transitive descendants in `Axis` DFS order.
    Descendant,
}

/// Compiled axis traversal descriptor referenced by [`HopOp::Axis`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct PatternAxisSpec {
    /// Traversal direction.
    pub direction: AxisPatternDir,
    /// Domain admission predicate (determines which relatives are admitted / stop `NearestAncestor`).
    pub domain: NodeCheck,
    /// Whether `Axis` stops at the first admitted relative.
    pub exists: ExistsMark,
}

/// Ordinal comparison predicate attached to each counted child in a [`ChildCountSpec`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ChildOrdinalGuard {
    /// Comparison operator against the child's tree ordinal.
    pub op: Comparator,
    /// Literal ordinal bound.
    pub ordinal: PatternChildOrdinal,
}

/// Joined `(left, right)` register pair resolved from an antijoin's key columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AntijoinRegPair {
    /// Register on the host (left) chain.
    pub(crate) host: PrefixReg,
    /// Matching register on the excluded (right) chain.
    pub(crate) rhs: PrefixReg,
}

/// Specification for counting direct children of a bound register (`GroupCount` fusion).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ChildCountSpec {
    /// Predicate that each counted direct child must satisfy.
    pub(crate) child_check: NodeCheck,
    /// Optional ordinal literal guards required on each counted child.
    pub(crate) child_ordinals: Box<[ChildOrdinalGuard]>,
}

/// Pairwise, ordinal, or child-count guard evaluated on bound registers inside a [`TreePattern`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PatternGuard {
    /// Two registers must bind distinct positions (`regs[left] != regs[right]`).
    RegNe(PrefixReg, PrefixReg),
    /// Compare `tree.ordinal_of(regs[left]) <op> tree.ordinal_of(regs[right])`.
    OrdinalCmp(PrefixReg, PrefixReg, Comparator),
    /// Compare `tree.ordinal_of(regs[reg]) <op> literal`.
    OrdinalLit(PrefixReg, Comparator, PatternChildOrdinal),
    /// Compare matching direct child count of `regs[reg]` against `lit`.
    ChildCountLit(PrefixReg, ChildCountIdx, Comparator, PatternCountLit),
}

/// Polarity of a semi-join or anti-join witness check rooted at a pattern register.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CheckPolarity {
    /// Succeeds iff at least one witness satisfies the probe chain (`Has*`).
    Exists,
    /// Succeeds iff zero witnesses satisfy the probe chain (`NotHas*` / `Antijoin`).
    NotExists,
}

/// One traversal hop inside an [`ExistentialCheck`] witness probe.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum ProbeStep {
    /// Hop from current child `p` to `parent_of(p)` (`p != 0 && parent != p`).
    ToParent {
        /// Optional field predicate on child `p` before stepping to parent.
        child_field: FieldCondition,
        /// Predicate on the reached parent position.
        target: NodeCheck,
    },
    /// Iterate direct children of current parent `p`.
    ToChild {
        /// Predicate on the reached child position (includes its `field` constraint).
        target: NodeCheck,
    },
    /// Iterate siblings of current element `p` (`s != p`, same parent, `p != 0 && parent != p`).
    ToSibling {
        /// Optional field constraint required on `p` itself.
        self_field: FieldCondition,
        /// Optional comparison `ordinal(sibling) <op> ordinal(p)`.
        ordinal_cmp: Option<Comparator>,
        /// Predicate on the sibling position (includes its `field` constraint).
        target: NodeCheck,
    },
    /// Traverse an axis from current position `p` into a relative satisfying `domain` and `target`.
    Axis {
        /// Axis direction.
        direction: AxisPatternDir,
        /// Domain admission filter (controls `NearestAncestor` stopping).
        domain: NodeCheck,
        /// Post-axis filter on the reached relative.
        target: NodeCheck,
    },
}

/// Semi-join (`Exists`) or anti-join (`NotExists`) witness probe rooted at `host`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ExistentialCheck {
    /// Host register whose bound `Position` starts the probe.
    pub(crate) host: PrefixReg,
    /// `Exists` or `NotExists`.
    pub(crate) polarity: CheckPolarity,
    /// Additional node predicate that `host` itself must satisfy for a witness to exist.
    pub(crate) host_cond: NodeCheck,
    /// Linear chain of `0..=3` hops from `host`.
    pub(crate) steps: Box<[ProbeStep]>,
}

/// One hop in an [`AnchorPlan`] binding `target` from an already-bound register `from`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum HopOp {
    /// O(1) parent lookup: `target = parent_of(from)` (`from != 0 && parent != from`).
    ToParent {
        /// Already-bound child register.
        from: PrefixReg,
        /// Newly bound parent register.
        target: PrefixReg,
    },
    /// Iterate direct children of already-bound `from` into `target`.
    ToChild {
        /// Already-bound parent register.
        from: PrefixReg,
        /// Newly bound child register.
        target: PrefixReg,
    },
    /// Verify `parent_of(child) == parent` when both registers are already bound.
    VerifyParent {
        /// Already-bound child register.
        child: PrefixReg,
        /// Already-bound parent register.
        parent: PrefixReg,
    },
    /// Execute compiled axis descriptor `axis` from already-bound `from` into `target`.
    Axis {
        /// Already-bound origin register.
        from: PrefixReg,
        /// Newly bound relative register.
        target: PrefixReg,
        /// Index into [`TreePattern::axes`].
        axis: PatternAxisIdx,
    },
}

/// One precompiled traversal plan starting from a kind-constrained anchor register.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct AnchorPlan {
    /// Register whose `nodes[anchor].required_kinds` posting list(s) drive the scan.
    pub(crate) anchor: PrefixReg,
    /// Ordered hops binding every remaining register.
    pub(crate) hops: Box<[HopOp]>,
    /// Static branching tie-breaker (lower is preferred on equal posting counts).
    pub(crate) branch_weight: AnchorWeight,
}

/// Compiled multi-hop tree pattern over `1..=MAX_PATTERN_REGS` registers.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TreePattern {
    /// Per-register node checks (`1..=MAX_PATTERN_REGS`).
    pub(crate) nodes: Box<[NodeCheck]>,
    /// Compiled axis descriptors referenced by `HopOp::Axis`.
    pub(crate) axes: Box<[PatternAxisSpec]>,
    /// Pairwise and ordinal guards over bound registers.
    pub(crate) guards: Box<[PatternGuard]>,
    /// Existential / anti-existential witness probes attached to registers.
    pub(crate) checks: Box<[ExistentialCheck]>,
    /// Direct child-count specifications referenced by [`PatternGuard::ChildCountLit`] and [`PrefixOutCol::ChildCount`].
    pub(crate) child_counts: Box<[ChildCountSpec]>,
    /// Precompiled anchor plans (at least 1); runtime picks the rarest anchor per file.
    pub(crate) anchors: Box<[AnchorPlan]>,
    /// Registers written per matched tuple into `PrefixScratch::hit_positions` (`1..=MAX_PATTERN_REGS`).
    pub(crate) emit_regs: Box<[PrefixReg]>,
    /// Sorted unique kind words from upstream text-reading `Select` nodes requiring span validation.
    pub(crate) upstream_text_kinds: Box<[LiteralWord]>,
    /// Sorted unique non-empty field words from upstream field-bucketed text-reading nodes requiring span validation.
    pub(crate) upstream_text_fields: Box<[LiteralWord]>,
    /// Sorted unique kind words from `NotExists`/axis-domain text-reading nodes validated only on non-empty left.
    pub(crate) rhs_text_kinds: Box<[LiteralWord]>,
    /// Sorted unique non-empty field words from `NotExists`/axis-domain text-reading nodes validated only on non-empty left.
    pub(crate) rhs_text_fields: Box<[LiteralWord]>,
    /// Whether an unfiltered upstream text-reading source requires a once-per-file full span check.
    pub(crate) upstream_all_spans: Presence,
    /// Whether an unfiltered RHS/probed text-reading source requires a once-per-file full span check on non-empty left.
    pub(crate) rhs_all_spans: Presence,
}

/// Pre-resolved `KindBits` CSR lookup table for all [`TreePattern`] matchers in a program.
/// Eliminates all per-file `O(vocab_size)` scans of `kind_words` during pattern execution.
#[derive(Clone, Debug, Default)]
pub struct PatternKindDispatch {
    /// Starting node-slot offset into `node_offsets` for each `PrefixMatcherId` (`u32::MAX` for single-node).
    pub(crate) matcher_node_base: Box<[PrefixDispatchOffset]>,
    /// Starting text-bucket slot index (`2` slots per pattern: upstream, rhs) per `PrefixMatcherId`.
    pub(crate) matcher_text_base: Box<[PrefixDispatchOffset]>,
    /// CSR offsets into `node_codes` indexed by `node_base + reg_idx`.
    pub(crate) node_offsets: Box<[PrefixDispatchOffset]>,
    /// Flat resolved `KindBits` for every `TreePattern::nodes[r].required_kinds`.
    pub(crate) node_codes: Box<[KindBits]>,
    /// CSR offsets into `text_codes` indexed by `text_base` (upstream) and `text_base + 1` (rhs).
    pub(crate) text_offsets: Box<[PrefixDispatchOffset]>,
    /// Flat resolved `KindBits` for `upstream_text_kinds` and `rhs_text_kinds`.
    pub(crate) text_codes: Box<[KindBits]>,
}

/// One branch of a fused `MatcherPlan::Union` node.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct UnionBranch {
    /// Deduplicated underlying `SingleNode` or `TreePattern` matcher for this branch.
    pub(crate) matcher: PrefixMatcherId,
    /// Output columns aligned to the `Union` node's schema (register indices address branch hit slots).
    pub(crate) output: Box<[PrefixOutCol]>,
    /// Whether this branch's own rows may contain duplicates before union deduplication.
    pub(crate) dedup: PrefixDedup,
}

/// Execution plan for one deduplicated [`PrefixMatcher`].
#[derive(Clone, Debug, Hash)]
pub(crate) enum MatcherPlan {
    /// Wave C3b single-node CSR kind-dispatched matcher (zero multi-hop overhead).
    SingleNode {
        /// Sorted unique dictionary kind words enabling CSR kind dispatch (non-empty).
        required_kinds: Box<[LiteralWord]>,
        /// Compiled filter evaluated against candidate elements of `required_kinds`.
        condition: PrefixCondition,
        /// Whether the underlying base tree projection reads column 2 (`text`), requiring span validation.
        reads_base_text: Presence,
        /// Whether `condition` inspects element `text` bytes.
        needs_text: Presence,
        /// Whether `condition` inspects raw source `span` bytes (`SourceMatches`).
        needs_span: Presence,
    },
    /// Wave C3c multi-hop tree-pattern matcher over `[Position; MAX_PATTERN_REGS]` registers.
    TreePattern(Box<TreePattern>),
    /// Wave C3d union of `2..=MAX_UNION_BRANCHES` compatible `SingleNode`/`TreePattern` matchers.
    Union(Box<[UnionBranch]>),
}

/// One deduplicated syntax prefix matcher compiled from `BoundGraph`.
#[derive(Clone, Debug, Hash)]
pub struct PrefixMatcher {
    /// Native `TreeForm::Elements` relation input feeding this matcher.
    pub(crate) relation: RelationInput,
    /// Optional native `TreeForm::Edges` relation input when the pattern traverses edges/axes.
    pub(crate) edges_relation: Option<RelationInput>,
    /// Single-node CSR or multi-hop tree-pattern execution plan.
    pub(crate) plan: MatcherPlan,
}

/// Per-node lazy materialization recipe pointing to a deduplicated [`PrefixMatcher`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrefixNodeBinding {
    /// Deduplicated matcher producing hit tuples for this node.
    pub(crate) matcher: PrefixMatcherId,
    /// Output columns in physical table order (register indices address emitted hit slots `0..stride`).
    pub(crate) output: Box<[PrefixOutCol]>,
    /// Whether lazy materialization must deduplicate projected rows.
    pub(crate) dedup: PrefixDedup,
    /// Whether non-empty hits materialize directly or delegate to `RunService`.
    pub(crate) mode: PrefixMaterializeMode,
}

/// Immutable CSR syntax prefix program attached to a [`crate::prepare::types::PreparedProgram`].
#[derive(Default, Debug)]
pub struct SyntaxPrefixProgram {
    /// Deterministic fingerprint over compiled matchers and node mappings.
    pub(crate) fingerprint: PrefixFingerprint,
    /// Snapshot of `kind_words` used to pre-build `kind_offsets` / `kind_entries` at prepare time.
    pub(crate) kind_words_snapshot: Box<[LiteralWord]>,
    /// CSR offsets indexed by `u16 KindBits` (`len == kind_count + 1` when pre-built, else empty).
    pub(crate) kind_offsets: Box<[PrefixDispatchOffset]>,
    /// Flat CSR matcher entries sliced by `kind_offsets[code]..kind_offsets[code + 1]`.
    pub(crate) kind_entries: Box<[PrefixMatcherId]>,
    /// Pre-resolved `KindBits` CSR for all `TreePattern` matchers (empty if `kind_words` absent at prepare).
    pub(crate) pattern_dispatch: PatternKindDispatch,
    /// Deduplicated byte predicates referenced by `matchers`.
    pub(crate) predicates: Box<[BytePredicate]>,
    /// Deduplicated constant UTF-8 text literals referenced by [`PrefixOutCol::ConstText`].
    pub(crate) texts: Box<[PrefixPatternBytes]>,
    /// Deduplicated single-node, multi-hop, and union matchers.
    pub(crate) matchers: Box<[PrefixMatcher]>,
    /// Dense per-`PlanNodeId` binding table (`None` for non-prefix nodes).
    pub(crate) node_to_binding: Box<[Option<PrefixNodeBinding>]>,
    /// Dense per-`PlanNodeId` matcher lookup table (`None` for non-prefix nodes).
    pub(crate) node_to_matcher: Box<[Option<PrefixMatcherId>]>,
}

/// Whether the prefix optimizer can implement this part of the plan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lowering<T> {
    /// Use the compiled value for syntax evaluation.
    Compiled(T),
    /// Leave this operation to the general evaluator.
    Declined,
}

/// The empty exclusion set accepts every field, including an absent field.
impl Default for FieldCondition {
    fn default() -> Self {
        Self::Negative {
            words: Box::new([]),
            matches_empty: Presence::Present,
        }
    }
}

/// Classify conditions whose truth is known before reading the field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FieldConstraint {
    /// Every field and an absent field satisfy the predicate.
    Always,
    /// No field can satisfy the predicate.
    Never,
    /// The field must be inspected to determine the result.
    Conditional,
}

impl From<&FieldCondition> for FieldConstraint {
    fn from(condition: &FieldCondition) -> Self {
        match condition {
            FieldCondition::Negative {
                words,
                matches_empty: Presence::Present,
            } if words.is_empty() => Self::Always,
            FieldCondition::Positive {
                words,
                matches_empty: Presence::Absent,
            } if words.is_empty() => Self::Never,
            FieldCondition::Positive { .. } | FieldCondition::Negative { .. } => Self::Conditional,
        }
    }
}

/// Complement both the set of field words and the absent-field decision.
impl Not for FieldCondition {
    type Output = Self;
    fn not(self) -> Self::Output {
        let flip = |pres: Presence| match pres {
            Presence::Present => Presence::Absent,
            Presence::Absent => Presence::Present,
        };
        match self {
            FieldCondition::Positive {
                words,
                matches_empty,
            } => FieldCondition::Negative {
                words,
                matches_empty: flip(matches_empty),
            },
            FieldCondition::Negative {
                words,
                matches_empty,
            } => FieldCondition::Positive {
                words,
                matches_empty: flip(matches_empty),
            },
        }
    }
}

/// Intersect sorted field sets, preserving their positive or negative representation.
impl BitAnd for FieldCondition {
    type Output = Self;
    fn bitand(self, rhs: Self) -> Self::Output {
        let both = |left_empty: Presence, right_empty: Presence| {
            if left_empty == Presence::Present && right_empty == Presence::Present {
                Presence::Present
            } else {
                Presence::Absent
            }
        };
        match (self, rhs) {
            (
                FieldCondition::Positive {
                    words: lhs,
                    matches_empty: l_emp,
                },
                FieldCondition::Positive {
                    words: rhs,
                    matches_empty: r_emp,
                },
            ) => {
                let inter: Vec<LiteralWord> = lhs
                    .iter()
                    .copied()
                    .filter(|word| rhs.binary_search(word).is_ok())
                    .collect();
                FieldCondition::Positive {
                    words: inter.into_boxed_slice(),
                    matches_empty: both(l_emp, r_emp),
                }
            }
            (
                FieldCondition::Positive {
                    words: pos,
                    matches_empty: p_emp,
                },
                FieldCondition::Negative {
                    words: neg,
                    matches_empty: n_emp,
                },
            )
            | (
                FieldCondition::Negative {
                    words: neg,
                    matches_empty: n_emp,
                },
                FieldCondition::Positive {
                    words: pos,
                    matches_empty: p_emp,
                },
            ) => {
                let diff: Vec<LiteralWord> = pos
                    .iter()
                    .copied()
                    .filter(|word| neg.binary_search(word).is_err())
                    .collect();
                FieldCondition::Positive {
                    words: diff.into_boxed_slice(),
                    matches_empty: both(p_emp, n_emp),
                }
            }
            (
                FieldCondition::Negative {
                    words: lhs,
                    matches_empty: l_emp,
                },
                FieldCondition::Negative {
                    words: rhs,
                    matches_empty: r_emp,
                },
            ) => {
                let mut merged = [lhs.as_ref(), rhs.as_ref()].concat();
                merged.sort_unstable();
                merged.dedup();
                FieldCondition::Negative {
                    words: merged.into_boxed_slice(),
                    matches_empty: both(l_emp, r_emp),
                }
            }
        }
    }
}

/// Union through De Morgan's law, including the absent-field decision.
impl BitOr for FieldCondition {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self::Output {
        !(!self & !rhs)
    }
}

/// An unconstrained check accepts every position without reading text or spans.
impl Default for NodeCheck {
    fn default() -> Self {
        Self {
            required_kinds: Box::new([]),
            condition: PrefixCondition::Always,
            field: FieldCondition::default(),
            must_have_parent: Presence::Absent,
            reads_base_text: Presence::Absent,
            needs_text: Presence::Absent,
            needs_span: Presence::Absent,
            seed: None,
        }
    }
}

/// Inspect whether a [`PrefixCondition`] needs element `text` bytes and/or raw `span` bytes.
impl From<&PrefixCondition> for ConditionNeeds {
    fn from(cond: &PrefixCondition) -> Self {
        fn visit_atom(atom: &PrefixAtom, needs: &mut ConditionNeeds) {
            match atom {
                PrefixAtom::Text(_) | PrefixAtom::NotText(_) => needs.text = Presence::Present,
                PrefixAtom::SpanRegex(_) => needs.span = Presence::Present,
                PrefixAtom::KindEq(_)
                | PrefixAtom::KindNe(_)
                | PrefixAtom::KindIn(_)
                | PrefixAtom::KindNotIn(_) => {}
            }
        }
        fn visit_expr(expr: &PrefixExpr, needs: &mut ConditionNeeds) {
            match expr {
                PrefixExpr::Atom(atom) => visit_atom(atom, needs),
                PrefixExpr::Not(inner) => visit_expr(inner, needs),
                PrefixExpr::And(items) | PrefixExpr::Or(items) => {
                    for item in items {
                        visit_expr(item, needs);
                    }
                }
            }
        }
        let mut needs = ConditionNeeds {
            text: Presence::Absent,
            span: Presence::Absent,
        };
        match cond {
            PrefixCondition::Always => {}
            PrefixCondition::All(atoms) => {
                for atom in atoms {
                    visit_atom(atom, &mut needs);
                }
            }
            PrefixCondition::Tree(expr) => visit_expr(expr, &mut needs),
        }
        needs
    }
}
