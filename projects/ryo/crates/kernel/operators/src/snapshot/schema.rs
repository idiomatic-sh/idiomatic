//! Plain-data snapshot types mirroring [`crate::prepare::concepts::prefix::types::SyntaxPrefixProgram`]
//! without serialization dependencies.

use crate::compare::types::Comparator;
use crate::operands::types::ExistsMark;
use crate::steps::types::RelationInput;
use ryo_table::table::types::{CellKind, CellWord};
use ryo_tree::tree_read::types::Presence;

/// Dense index into [`crate::snapshot::types::PreparedSnapshot::regexes`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RegexPoolId(pub u32);

/// Dense index into [`crate::snapshot::types::PreparedSnapshot::globs`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GlobPoolId(pub u32);

/// Interned word bit-pattern captured in a snapshot (`LiteralWord`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SnapshotWord(pub u64);

/// Raw owned byte sequence captured in a snapshot.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SnapshotBytes(pub Vec<u8>);

/// Dense register index inside a tree pattern (`0..MAX_PATTERN_REGS`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PatternRegIndex(pub u8);

/// Dense matcher index inside [`SyntaxPrefixSnapshot::matchers`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MatcherIndex(pub u32);

/// Dense byte-predicate index inside [`SyntaxPrefixSnapshot::byte_predicates`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PredicateIndex(pub u32);

/// Dense constant-text index inside [`SyntaxPrefixSnapshot::const_texts`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PrefixTextIndex(pub u32);

/// Dense child-count specification index inside [`TreePatternSnapshot::count_specs`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ChildCountIndex(pub u8);

/// Dense axis specification index inside [`TreePatternSnapshot::axis_specs`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AxisIndex(pub u8);

/// Static branch weight heuristic for one anchor plan.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BranchWeight(pub u8);

/// 64-bit structural fingerprint of a compiled prefix program.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PrefixFingerprintValue(pub u64);

/// Sibling ordinal literal in a child-ordinal guard.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct OrdinalValue(pub u32);

/// Signed 64-bit literal threshold in a pattern guard or numeric predicate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SignedCount(pub i64);

/// Optional single-node seed matcher index on a [`NodeCheckSnapshot`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OptionalSeed {
    /// No seed matcher.
    Absent,
    /// Index into `SyntaxPrefixSnapshot::matchers`.
    Matcher(MatcherIndex),
}

/// Optional edges relation input on a [`PrefixMatcherSnapshot`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OptionalEdges {
    /// No edges relation.
    Absent,
    /// Relation input supplying `syntax-edges`.
    Relation(RelationInput),
}

/// Optional comparator on a sibling probe step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OptionalComparator {
    /// No ordinal comparison.
    Absent,
    /// Required ordinal comparator.
    Required(Comparator),
}

/// Optional prefix node binding per prepared graph node.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OptionalNodeBinding {
    /// Node is not materialized by the prefix pass.
    Absent,
    /// Node is materialized by this prefix binding.
    Bound(PrefixNodeBindingSnapshot),
}

/// Optional prefix matcher index per prepared graph node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OptionalMatcherIndex {
    /// Node has no associated matcher.
    Absent,
    /// Matcher index associated with this node.
    Matcher(MatcherIndex),
}

/// Plain-data snapshot of `BytePredicate`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BytePredicateSnapshot {
    /// Exact byte equality.
    Eq(SnapshotBytes),
    /// Exact byte inequality.
    Ne(SnapshotBytes),
    /// Membership in a set of byte strings.
    InSet(Vec<SnapshotBytes>),
    /// Non-membership in a set of byte strings.
    NotInSet(Vec<SnapshotBytes>),
    /// Prefix match.
    StartsWith(SnapshotBytes),
    /// Suffix match.
    EndsWith(SnapshotBytes),
    /// Pooled regex index in `PreparedSnapshot::regexes`.
    Regex(RegexPoolId),
    /// Pooled glob set index in `PreparedSnapshot::globs`.
    Glob(GlobPoolId),
}

/// Plain-data snapshot of `PrefixAtom`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PrefixAtomSnapshot {
    /// Text predicate index in `SyntaxPrefixSnapshot::byte_predicates`.
    Text(PredicateIndex),
    /// Negated text predicate index.
    NotText(PredicateIndex),
    /// Span regex predicate index.
    SpanRegex(PredicateIndex),
    /// Exact kind equality.
    KindEq(SnapshotWord),
    /// Exact kind inequality.
    KindNe(SnapshotWord),
    /// Kind membership in interned kind words.
    KindIn(Vec<SnapshotWord>),
    /// Kind exclusion in interned kind words.
    KindNotIn(Vec<SnapshotWord>),
}

/// Plain-data snapshot of `PrefixExpr`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PrefixExprSnapshot {
    /// Leaf atomic predicate.
    Atom(PrefixAtomSnapshot),
    /// Negation.
    Not(Box<Self>),
    /// Conjunction.
    And(Vec<Self>),
    /// Disjunction.
    Or(Vec<Self>),
}

/// Plain-data snapshot of `PrefixCondition`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PrefixConditionSnapshot {
    /// Always true.
    Always,
    /// Flat conjunction of atoms.
    All(Vec<PrefixAtomSnapshot>),
    /// General boolean expression tree.
    Tree(PrefixExprSnapshot),
}

/// Plain-data snapshot of `PrefixPhysicalCol`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrefixPhysicalColSnapshot {
    /// Element node ID.
    Id,
    /// Interned kind word.
    Kind,
    /// Interned field word.
    Field,
    /// Sibling ordinal within parent.
    Ordinal,
    /// Interned element text.
    Text,
    /// Packed source span.
    Span,
    /// File identifier.
    File,
}

/// Plain-data snapshot of `PrefixOutCol`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrefixOutColSnapshot {
    /// Physical column projected from pattern register `reg`.
    Tree(PatternRegIndex, PrefixPhysicalColSnapshot),
    /// Constant scalar cell value.
    Const(CellKind, CellWord),
    /// Interned constant text from `SyntaxPrefixSnapshot::const_texts`.
    ConstText(PrefixTextIndex),
    /// Child-count computed on register `reg` using `TreePatternSnapshot::count_specs[spec_idx]`.
    ChildCount(PatternRegIndex, ChildCountIndex),
}

/// Plain-data snapshot of `PrefixDedup`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrefixDedupSnapshot {
    /// Emit all matches without deduplication.
    None,
    /// Deduplicate full emitted rows.
    Distinct,
}

/// Plain-data snapshot of `PrefixMaterializeMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrefixMaterializeModeSnapshot {
    /// Emit directly from the prefix matcher.
    Direct,
    /// Fall back to relational evaluation.
    Fallback,
}

/// Plain-data snapshot of `FieldCondition`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FieldConditionSnapshot {
    /// Positive field set (`words` plus whether empty field is allowed).
    Positive {
        /// Allowed non-empty field words.
        words: Vec<SnapshotWord>,
        /// Whether empty field matches.
        matches_empty: Presence,
    },
    /// Negative field set (`words` plus whether empty field is excluded).
    Negative {
        /// Excluded non-empty field words.
        words: Vec<SnapshotWord>,
        /// Whether empty field is excluded.
        matches_empty: Presence,
    },
}

/// Packed presence flags for [`NodeCheckSnapshot`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NodeCheckFlags {
    /// Whether element must have a parent.
    pub must_have_parent: Presence,
    /// Whether the predicate reads base element text.
    pub reads_base_text: Presence,
    /// Whether downstream consumers need element text interned.
    pub needs_text: Presence,
    /// Whether downstream consumers need source spans.
    pub needs_span: Presence,
}

/// Plain-data snapshot of `NodeCheck`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NodeCheckSnapshot {
    /// Required kind words (empty means any kind).
    pub kinds: Vec<SnapshotWord>,
    /// Element-level condition.
    pub cond: PrefixConditionSnapshot,
    /// Field constraint.
    pub field_cond: FieldConditionSnapshot,
    /// Grouped presence flags.
    pub flags: NodeCheckFlags,
    /// Optional single-node seed matcher index.
    pub seed_matcher: OptionalSeed,
}

/// Plain-data snapshot of `AxisPatternDir`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AxisPatternDirSnapshot {
    /// Parent axis.
    Parent,
    /// Child axis.
    Child,
    /// Ancestor axis.
    Ancestor,
    /// Nearest-ancestor axis.
    NearestAncestor,
    /// Next-sibling axis.
    NextSibling,
    /// Previous-sibling axis.
    PreviousSibling,
    /// Descendant axis.
    Descendant,
}

/// Plain-data snapshot of `PatternAxisSpec`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PatternAxisSpecSnapshot {
    /// Axis direction.
    pub axis_dir: AxisPatternDirSnapshot,
    /// Domain node predicate.
    pub domain_check: NodeCheckSnapshot,
    /// Existence marker (`ExistsMark::Marked` vs `ExistsMark::Unmarked`).
    pub exists_mark: ExistsMark,
}

/// Plain-data snapshot of `ChildOrdinalGuard`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChildOrdinalGuardSnapshot {
    /// Comparison operator.
    pub op: Comparator,
    /// Literal sibling ordinal.
    pub ordinal: OrdinalValue,
}

/// Plain-data snapshot of `ChildCountSpec`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChildCountSpecSnapshot {
    /// Predicate applied to each candidate child.
    pub child_check: NodeCheckSnapshot,
    /// Additional ordinal guards on matching children.
    pub child_ordinals: Vec<ChildOrdinalGuardSnapshot>,
}

/// Plain-data snapshot of `PatternGuard`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PatternGuardSnapshot {
    /// Distinct node IDs across two registers.
    RegNe(PatternRegIndex, PatternRegIndex),
    /// Sibling ordinal comparison between two registers.
    OrdinalCmp(PatternRegIndex, PatternRegIndex, Comparator),
    /// Sibling ordinal comparison against a literal.
    OrdinalLit(PatternRegIndex, Comparator, OrdinalValue),
    /// Child count comparison on `(reg, child_count_spec_idx)` against a literal.
    ChildCountLit(PatternRegIndex, ChildCountIndex, Comparator, SignedCount),
}

/// Plain-data snapshot of `CheckPolarity`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckPolaritySnapshot {
    /// Witness must exist (semi-join).
    Exists,
    /// No witness may exist (anti-join).
    NotExists,
}

/// Plain-data snapshot of `ProbeStep`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProbeStepSnapshot {
    /// Walk from current node to parent with field filter.
    ToParent {
        /// Child field constraint.
        child_field: FieldConditionSnapshot,
        /// Target parent predicate.
        target: NodeCheckSnapshot,
    },
    /// Walk from current node to any matching child.
    ToChild {
        /// Target child predicate.
        target: NodeCheckSnapshot,
    },
    /// Walk from current node to a matching sibling.
    ToSibling {
        /// Self field constraint.
        self_field: FieldConditionSnapshot,
        /// Optional ordinal comparison.
        ordinal_cmp: OptionalComparator,
        /// Target sibling predicate.
        target: NodeCheckSnapshot,
    },
    /// Walk along a tree axis within `domain`.
    Axis {
        /// Axis direction.
        direction: AxisPatternDirSnapshot,
        /// Domain predicate.
        domain: NodeCheckSnapshot,
        /// Target node predicate.
        target: NodeCheckSnapshot,
    },
}

/// Semi-join or anti-join witness probe rooted at `host_reg`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExistentialCheckSnapshot {
    /// Host register starting the probe.
    pub host_reg: PatternRegIndex,
    /// `Exists` vs `NotExists` polarity.
    pub check_polarity: CheckPolaritySnapshot,
    /// Additional node predicate on `host_reg`.
    pub host_check: NodeCheckSnapshot,
    /// Linear chain of hops from `host_reg`.
    pub probe_steps: Vec<ProbeStepSnapshot>,
}

/// Plain-data snapshot of `HopOp`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HopOpSnapshot {
    /// Hop to parent.
    ToParent {
        /// Source register.
        from: PatternRegIndex,
        /// Destination register.
        target: PatternRegIndex,
    },
    /// Hop to matching children.
    ToChild {
        /// Source register.
        from: PatternRegIndex,
        /// Destination register.
        target: PatternRegIndex,
    },
    /// Verify `parent(child) == parent`.
    VerifyParent {
        /// Child register.
        child: PatternRegIndex,
        /// Parent register.
        parent: PatternRegIndex,
    },
    /// Walk axis `axis` from `from` to `target`.
    Axis {
        /// Source register.
        from: PatternRegIndex,
        /// Destination register.
        target: PatternRegIndex,
        /// Index into `TreePatternSnapshot::axis_specs`.
        axis: AxisIndex,
    },
}

/// Plain-data snapshot of `AnchorPlan`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnchorPlanSnapshot {
    /// Starting register.
    pub anchor_reg: PatternRegIndex,
    /// Ordered sequence of hops filling all remaining registers.
    pub hop_ops: Vec<HopOpSnapshot>,
    /// Static cost weight.
    pub weight: BranchWeight,
}

/// Text/span pre-interning demand metadata for a [`TreePatternSnapshot`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PatternDemandSnapshot {
    /// Upstream text-interned kind words.
    pub upstream_text_kinds: Vec<SnapshotWord>,
    /// Upstream text-interned field words.
    pub upstream_text_fields: Vec<SnapshotWord>,
    /// RHS text-interned kind words.
    pub rhs_text_kinds: Vec<SnapshotWord>,
    /// RHS text-interned field words.
    pub rhs_text_fields: Vec<SnapshotWord>,
    /// Whether upstream requires all spans.
    pub upstream_all_spans: Presence,
    /// Whether RHS requires all spans.
    pub rhs_all_spans: Presence,
}

/// Plain-data snapshot of `TreePattern`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreePatternSnapshot {
    /// Register predicates (`1..=MAX_PATTERN_REGS`).
    pub reg_nodes: Vec<NodeCheckSnapshot>,
    /// Axis specifications referenced by `HopOpSnapshot::Axis`.
    pub axis_specs: Vec<PatternAxisSpecSnapshot>,
    /// Cross-register and literal guards.
    pub pattern_guards: Vec<PatternGuardSnapshot>,
    /// Semi-join and anti-join witness checks.
    pub witness_checks: Vec<ExistentialCheckSnapshot>,
    /// Wave D3 child-count specifications.
    pub count_specs: Vec<ChildCountSpecSnapshot>,
    /// Per-anchor execution plans.
    pub anchor_plans: Vec<AnchorPlanSnapshot>,
    /// Registers projected into output columns.
    pub emitted_regs: Vec<PatternRegIndex>,
    /// Text/span demand metadata.
    pub demands: PatternDemandSnapshot,
}

/// Plain-data snapshot of `UnionBranch`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnionBranchSnapshot {
    /// Sub-matcher index in `SyntaxPrefixSnapshot::matchers`.
    pub branch_matcher: MatcherIndex,
    /// Output projection for this branch.
    pub branch_output: Vec<PrefixOutColSnapshot>,
    /// Deduplication mode for this branch.
    pub branch_dedup: PrefixDedupSnapshot,
}

/// Plain-data snapshot of `MatcherPlan`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MatcherPlanSnapshot {
    /// Single-node filter matcher.
    SingleNode {
        /// Required kind words.
        required_kinds: Vec<SnapshotWord>,
        /// Element condition.
        condition: PrefixConditionSnapshot,
        /// Reads base text flag.
        reads_base_text: Presence,
        /// Needs text flag.
        needs_text: Presence,
        /// Needs span flag.
        needs_span: Presence,
    },
    /// Multi-register tree pattern matcher.
    TreePattern(Box<TreePatternSnapshot>),
    /// Union of multiple sub-matchers.
    Union(Vec<UnionBranchSnapshot>),
}

/// Plain-data snapshot of `PrefixMatcher`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrefixMatcherSnapshot {
    /// Syntax-tree relation input.
    pub tree_relation: RelationInput,
    /// Optional syntax-edges relation input.
    pub edges_input: OptionalEdges,
    /// Matcher execution plan.
    pub matcher_plan: MatcherPlanSnapshot,
}

/// Plain-data snapshot of `PrefixNodeBinding`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrefixNodeBindingSnapshot {
    /// Matcher index in `SyntaxPrefixSnapshot::matchers`.
    pub bound_matcher: MatcherIndex,
    /// Projected output columns.
    pub bound_output: Vec<PrefixOutColSnapshot>,
    /// Deduplication mode.
    pub bound_dedup: PrefixDedupSnapshot,
    /// Materialization mode.
    pub bound_mode: PrefixMaterializeModeSnapshot,
}

/// Plain-data snapshot of `SyntaxPrefixProgram`.
///
/// Derived CSR dispatch tables (`kind_offsets`, `kind_entries`, `pattern_dispatch`) are omitted
/// on the wire and rebuilt deterministically from `kind_words` and `matchers` on restore.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyntaxPrefixSnapshot {
    /// Structural fingerprint of the prefix program.
    pub prefix_fingerprint: PrefixFingerprintValue,
    /// Kind words snapshot used to rebuild CSR dispatch tables on restore.
    pub kind_words: Vec<SnapshotWord>,
    /// Deduplicated byte predicates referenced by `PrefixAtomSnapshot`.
    pub byte_predicates: Vec<BytePredicateSnapshot>,
    /// Interned constant texts referenced by `PrefixOutColSnapshot::ConstText`.
    pub const_texts: Vec<SnapshotBytes>,
    /// Compiled prefix matchers.
    pub matchers: Vec<PrefixMatcherSnapshot>,
    /// Per-graph-node prefix binding (`len == node_count`, or empty when disabled).
    pub node_bindings: Vec<OptionalNodeBinding>,
    /// Per-graph-node matcher index (`len == node_count`, or empty when disabled).
    pub node_matchers: Vec<OptionalMatcherIndex>,
}

/// Ordered snapshots of compiled prefix matchers.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PrefixMatcherSnapshots(pub Vec<PrefixMatcherSnapshot>);

impl core::ops::Deref for PrefixMatcherSnapshots {
    type Target = Vec<PrefixMatcherSnapshot>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for PrefixMatcherSnapshots {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<Vec<PrefixMatcherSnapshot>> for PrefixMatcherSnapshots {
    fn from(value: Vec<PrefixMatcherSnapshot>) -> Self {
        Self(value)
    }
}

impl From<PrefixMatcherSnapshots> for Vec<PrefixMatcherSnapshot> {
    fn from(value: PrefixMatcherSnapshots) -> Self {
        value.0
    }
}

impl FromIterator<PrefixMatcherSnapshot> for PrefixMatcherSnapshots {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = PrefixMatcherSnapshot>,
    {
        Self(iter.into_iter().collect())
    }
}
