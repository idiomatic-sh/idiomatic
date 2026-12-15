//! Internal compiler state, deduplication keys, and intermediate prefix pattern graphs.

use super::types::{
    AxisPatternDir, BytePredicate, CheckPolarity, ChildCountSpec, ExistentialCheck, FieldCondition,
    Lowering, NodeCheck, PatternGuard, PrefixAtom, PrefixCondition, PrefixDedup, PrefixMatcher,
    PrefixMatcherId, PrefixMaterializeMode, PrefixNodeBinding, PrefixOutCol, PrefixPatternBytes,
    PrefixPredicateId, PrefixReg, PrefixTextId, TreePattern, UnionBranch,
};
use crate::compare::types::LiteralWord;
use crate::operands::types::ExistsMark;
use crate::steps::types::RelationInput;
use crate::steps::types::SourceOrdinal;
use rustc_hash::FxHashMap;
use ryo_tree::tree_read::types::Presence;

/// Zero-allocation column lookup over either a single-source or two-source `Select` input map.
#[derive(Clone, Copy, Debug)]
pub enum PrefixColMap<'a> {
    /// Single-source column table (`source == 0`).
    Single(&'a [PrefixOutCol]),
    /// Two-source column tables (`source == 0` -> `left`, `source == 1` -> `right`), mapped to merged regs.
    Pair {
        /// Left source columns mapped to dense register indices.
        left: &'a [PrefixOutCol],
        /// Right source columns mapped to dense register indices.
        right: &'a [PrefixOutCol],
    },
    /// Single side of a two-source operator (`source == expected_source`).
    Side {
        /// Expected source ordinal (`0` or `1`).
        source: SourceOrdinal,
        /// Column table for that side.
        cols: &'a [PrefixOutCol],
    },
}

/// Deduplication key for [`BytePredicate`]s compiled into `SyntaxPrefixProgram::predicates`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum PredKey {
    /// Exact byte equality.
    Eq(PrefixPatternBytes),
    /// Exact byte inequality.
    Ne(PrefixPatternBytes),
    /// Sorted unique byte-slice membership.
    InSet(Box<[PrefixPatternBytes]>),
    /// Negated sorted unique byte-slice membership.
    NotInSet(Box<[PrefixPatternBytes]>),
    /// Prefix match.
    StartsWith(PrefixPatternBytes),
    /// Suffix match.
    EndsWith(PrefixPatternBytes),
    /// Byte regex pattern string.
    Regex(Box<str>),
    /// Compiled and interpreted glob pattern strings.
    Glob(Box<[Box<str>]>, Box<[Box<str>]>),
}

/// Deduplication key for [`PrefixMatcher`]s compiled into `SyntaxPrefixProgram::matchers`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum MatcherKey {
    /// Single-node Wave C3b CSR matcher.
    SingleNode {
        /// Underlying `Elements` relation input.
        relation: RelationInput,
        /// Sorted unique kind words enabling CSR dispatch.
        required_kinds: Box<[LiteralWord]>,
        /// Normalized element filter condition.
        condition: PrefixCondition,
        /// Whether base tree projection reads column 2 (`text`).
        reads_base_text: Presence,
    },
    /// Multi-hop Wave C3c tree-pattern matcher.
    TreePattern {
        /// Underlying `Elements` relation input.
        relation: RelationInput,
        /// Optional underlying `Edges` relation input.
        edges_relation: Option<RelationInput>,
        /// Canonical compiled tree pattern.
        pattern: Box<TreePattern>,
    },
    /// Wave C3d union of compatible `SingleNode`/`TreePattern` branches.
    Union {
        /// Deduplicated branch matchers paired with aligned output column recipes.
        branches: Box<[UnionBranch]>,
    },
}

/// Compile-time state of one tree-position register inside a [`ChainState`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegState {
    /// Accumulated kind/text/span-regex filter on this register.
    pub(crate) expr: CompiledExpr,
    /// Accumulated `tree.field_of(pos)` constraint on this register.
    pub(crate) field: FieldCondition,
    /// Whether this register came from an `Edges.child` requiring `pos != 0 && parent_of(pos) != pos`.
    pub(crate) must_have_parent: Presence,
    /// Whether the underlying `Elements` projection for this register read column 2 (`text`).
    pub(crate) reads_base_text: Presence,
    /// Whether this register came from an unfiltered `Elements` source reading text (fault-sensitive).
    pub(crate) unfiltered_text_source: Presence,
}

/// Structural link connecting two registers inside a compile-time [`ChainState`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum ChainLink {
    /// Direct tree edge (`parent_of(child) == parent`, `child != 0`, `parent != child`).
    ParentChild {
        /// Parent register.
        parent: PrefixReg,
        /// Child register.
        child: PrefixReg,
    },
    /// Native axis traversal from `from` to `related` constrained by `domain`.
    Axis {
        /// Origin register.
        from: PrefixReg,
        /// Reached relative register.
        related: PrefixReg,
        /// Axis traversal direction.
        direction: AxisPatternDir,
        /// Domain admission check.
        domain: NodeCheck,
        /// Existence-only stopping policy.
        exists: ExistsMark,
    },
}

/// Compile-time provenance accumulated along single-node and multi-hop syntax prefix DAGs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChainState {
    /// Underlying `TreeForm::Elements` relation input, if any register came from `Elements`.
    pub(crate) elements_rel: Option<RelationInput>,
    /// Underlying `TreeForm::Edges` relation input, if any edge/axis came from `Edges`.
    pub(crate) edges_rel: Option<RelationInput>,
    /// Per-register compile-time state (`1..=MAX_PATTERN_REGS`).
    pub(crate) regs: Vec<RegState>,
    /// Structural parent/child and axis links connecting `regs`.
    pub(crate) links: Vec<ChainLink>,
    /// Pairwise and ordinal guards on `regs`.
    pub(crate) guards: Vec<PatternGuard>,
    /// Semi-join / anti-join witness probes attached to `regs`.
    pub(crate) checks: Vec<ExistentialCheck>,
    /// Direct child-count specifications referenced by `guards` and `output_cols`.
    pub(crate) child_counts: Vec<ChildCountSpec>,
    /// Sorted unique kind words from upstream text-reading `Select` nodes requiring span validation.
    pub(crate) upstream_text_kinds: Vec<LiteralWord>,
    /// Sorted unique non-empty field words from upstream field-bucketed text-reading nodes.
    pub(crate) upstream_text_fields: Vec<LiteralWord>,
    /// Sorted unique kind words from `NotExists` / axis-domain text-reading nodes (validated on non-empty left).
    pub(crate) rhs_text_kinds: Vec<LiteralWord>,
    /// Sorted unique non-empty field words from `NotExists` / axis-domain text-reading nodes.
    pub(crate) rhs_text_fields: Vec<LiteralWord>,
    /// Whether an unfiltered upstream text-reading source requires a once-per-file full span check.
    pub(crate) upstream_all_spans: Presence,
    /// Whether an unfiltered RHS/probed text-reading source requires a once-per-file full span check on non-empty left.
    pub(crate) rhs_all_spans: Presence,
    /// Output columns in physical table order.
    pub(crate) output_cols: Box<[PrefixOutCol]>,
    /// Whether an earlier step already deduplicated rows without preserving unique keys.
    pub(crate) dedup: PrefixDedup,
    /// Whether this node materializes directly or delegates non-empty results to `RunService`.
    pub(crate) mode: PrefixMaterializeMode,
}

/// Intermediate boolean expression produced while compiling `Select` / `SourceMatches` chains.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CompiledExpr {
    /// Constant true (no additional filter).
    True,
    /// Constant false (unsatisfiable filter).
    False,
    /// Single atomic predicate.
    Atom(PrefixAtom),
    /// Negated sub-expression.
    Not(Box<CompiledExpr>),
    /// Conjunction of sub-expressions.
    And(Vec<CompiledExpr>),
    /// Disjunction of sub-expressions.
    Or(Vec<CompiledExpr>),
}

/// Lattice of required dictionary kind words extracted from a [`CompiledExpr`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum KindConstraint {
    /// No finite positive kind constraint yet.
    Any,
    /// Sorted unique set of allowed kind words (may be empty if contradictory).
    Only(Vec<LiteralWord>),
}

/// Temporary compiler builder holding deduplicated predicates, constant texts, and matchers during `prepare`.
#[derive(Default, Debug)]
pub struct PrefixCompiler {
    /// Deduplicated byte predicates.
    pub(crate) predicates: Vec<BytePredicate>,
    /// Predicate key -> dense [`PrefixPredicateId`].
    pub(crate) pred_index: FxHashMap<PredKey, PrefixPredicateId>,
    /// Deduplicated constant UTF-8 text literals for lazy interning (`Extend`).
    pub(crate) texts: Vec<PrefixPatternBytes>,
    /// Constant UTF-8 text bytes -> dense [`PrefixTextId`].
    pub(crate) text_index: FxHashMap<PrefixPatternBytes, PrefixTextId>,
    /// Deduplicated single-node, multi-hop, and union matchers.
    pub(crate) matchers: Vec<PrefixMatcher>,
    /// Matcher key -> dense [`PrefixMatcherId`].
    pub(crate) matcher_index: FxHashMap<MatcherKey, PrefixMatcherId>,
}

/// Result of compiling one `BoundNode` during prefix program construction.
#[derive(Debug, PartialEq, Eq)]
pub enum StepResult {
    /// Single tree-pattern or single-node chain.
    Single(Box<ChainState>),
    /// Fused multi-branch union of compatible `Direct` chains.
    Union(Vec<ChainState>),
}

/// Compiled [`TreePattern`] paired with output columns remapped to emitted hit slots `0..emit_regs.len()`.
#[derive(Debug, PartialEq, Eq)]
pub struct BuiltPattern {
    /// Canonical multi-hop tree pattern ready for deduplication.
    pub pattern: TreePattern,
    /// Output columns whose `Tree(slot, col)` indices directly address `emit_regs`.
    pub remapped_output: Box<[PrefixOutCol]>,
}

/// Single-chain results indexed by producer node for the current plan.
#[derive(Clone, Copy, Debug, Default)]
pub struct Chains<'a>(pub(crate) &'a [Option<ChainState>]);

/// Fused branches indexed by producer node for the current plan.
#[derive(Clone, Copy, Debug, Default)]
pub struct Unions<'a>(pub(crate) &'a [Option<Vec<ChainState>>]);

/// Corresponding per-node outputs from matcher registration.
#[derive(Debug, Default)]
pub struct NodeBindings {
    /// Projection recipe for each node that can materialize prefix hits.
    pub(crate) node_to_binding: Vec<Option<PrefixNodeBinding>>,
    /// Matching traversal for each optimized node.
    pub(crate) node_to_matcher: Vec<Option<PrefixMatcherId>>,
}

/// Physical outputs in projection order, borrowed before matcher emission.
impl AsRef<[PrefixOutCol]> for ChainState {
    fn as_ref(&self) -> &[PrefixOutCol] {
        &self.output_cols
    }
}

/// Witnesses retained by the lowered chain in evaluation order.
impl AsRef<[ExistentialCheck]> for ChainState {
    fn as_ref(&self) -> &[ExistentialCheck] {
        &self.checks
    }
}

impl<T> From<Lowering<T>> for Option<T> {
    fn from(decision: Lowering<T>) -> Self {
        match decision {
            Lowering::Compiled(value) => Some(value),
            Lowering::Declined => None,
        }
    }
}

/// Inspect which register a witness constrains and whether it must exist.
impl From<&ExistentialCheck> for (PrefixReg, CheckPolarity) {
    fn from(check: &ExistentialCheck) -> Self {
        (check.host, check.polarity)
    }
}
