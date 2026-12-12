//! Internal compiler state, deduplication keys, and intermediate prefix filter trees.

use super::types::{
    BytePredicate, PrefixAtom, PrefixCondition, PrefixDedup, PrefixMatcher, PrefixMatcherId,
    PrefixMaterializeMode, PrefixOutCol, PrefixPatternBytes, PrefixPredicateId,
};
use crate::compare::types::LiteralWord;
use crate::prepare::concepts::steps::types::RelationInput;
use rustc_hash::FxHashMap;
use ryo_tree::Presence;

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
pub(crate) struct MatcherKey {
    /// Underlying tree relation input.
    pub relation: RelationInput,
    /// Sorted unique kind words enabling CSR dispatch.
    pub required_kinds: Box<[LiteralWord]>,
    /// Normalized element filter condition.
    pub condition: PrefixCondition,
    /// Whether base tree projection reads column 2 (`text`).
    pub reads_base_text: Presence,
}

/// Compile-time provenance accumulated along a chain rooted at `Base(Tree(Elements))`.
#[derive(Clone, Debug)]
pub(crate) struct ChainState {
    /// Underlying `syntax-tree` relation input.
    pub relation: RelationInput,
    /// Whether the root tree projection reads column 2 (`text`).
    pub reads_base_text: Presence,
    /// Output columns in physical table order (tree prefix columns for `SourceMatches`).
    pub output_cols: Box<[PrefixOutCol]>,
    /// Accumulated element filter before kind-dispatch simplification.
    pub expr: CompiledExpr,
    /// Whether an earlier step already deduplicated rows without `Id`.
    pub dedup: PrefixDedup,
    /// Whether this node materializes directly or delegates non-empty results to `RunService`.
    pub mode: PrefixMaterializeMode,
}

/// Intermediate boolean expression produced while compiling `Select` / `SourceMatches` chains.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum CompiledExpr {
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

/// Temporary compiler builder holding deduplicated predicates and matchers during `prepare`.
#[derive(Default)]
pub(crate) struct PrefixCompiler {
    /// Deduplicated byte predicates.
    pub predicates: Vec<BytePredicate>,
    /// Predicate key -> dense [`PrefixPredicateId`].
    pub pred_index: FxHashMap<PredKey, PrefixPredicateId>,
    /// Deduplicated kind-dispatched matchers.
    pub matchers: Vec<PrefixMatcher>,
    /// Matcher key -> dense [`PrefixMatcherId`].
    pub matcher_index: FxHashMap<MatcherKey, PrefixMatcherId>,
}
