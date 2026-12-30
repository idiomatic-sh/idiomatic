//! Shared lowering vocabulary types exchanged across `pattern_plan` and `compare_plan`.

use crate::pattern_plan::types::{MatchClause, MatchValue};
use ryo_relations::description::types::KindVocabulary;
use ryo_relations::table::types::Count;
use ryo_ryoql::pattern::types::{ConstDefinition, PatternDefinition, StepDefinition};
use ryo_ryoql::query_tokens::types::WordText;
use std::collections::BTreeMap;

/// Shared `pattern`, `step`, and `const` definitions scoped to one rule or query program.
#[derive(Clone, Copy, Debug)]
pub struct RuleDefs<'a> {
    /// Declared `@pattern` macros.
    pub patterns: &'a [PatternDefinition],
    /// Declared `through` wrapper steps.
    pub steps: &'a [StepDefinition],
    /// Declared `const` word-set and tuple-table aliases.
    pub consts: &'a [ConstDefinition],
}

/// One expanded structural match clause together with its slot table and self-match aliases.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoundClause {
    /// Lowered structural match clause.
    pub matcher: MatchClause,
    /// Dense capture slot table in allocation order (`0` is projected).
    pub names: Vec<WordText>,
    /// Optional `contains_self` self-match alias map (`alias -> canonical`).
    pub aliases: BTreeMap<WordText, WordText>,
}

/// Ordered set of expanded structural match clauses produced by `bind_clause_set`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoundClauses(pub Vec<BoundClause>);

/// Shared compile-time environment for lowering `where` conditions, extents, and extract columns.
#[derive(Debug)]
pub struct ConditionEnv<'a> {
    /// Dense slot table in order of allocation (`0` is the projected binding).
    pub names: &'a mut Vec<WordText>,
    /// Optional `contains_self` self-match alias map (`alias -> canonical`).
    pub aliases: &'a BTreeMap<WordText, WordText>,
    /// Declared `const` string-set or tuple-table aliases in this rule.
    pub consts: &'a [ConstDefinition],
    /// Provider kind vocabulary for resolving `ancestor_count` / `child_count`.
    pub vocabulary: &'a KindVocabulary,
    /// Boundary between grammar nodes and lexical tokens.
    pub node_count: Count,
}

/// Compile-time scalar domain checked before opening any source file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScalarDomain {
    /// Structural compatibility has no ordering or textual representation.
    Expression,
    /// Borrowed source bytes.
    Text,
    /// Integer coordinates and arithmetic.
    Number,
    /// Fixed-arity tuple of scalar values.
    Tuple(Count),
}

/// Lowered extract scalar paired with its inferred compile-time domain.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoweredScalar {
    /// Lowered scalar expression.
    pub value: MatchValue,
    /// Inferred scalar domain.
    pub domain: ScalarDomain,
}
