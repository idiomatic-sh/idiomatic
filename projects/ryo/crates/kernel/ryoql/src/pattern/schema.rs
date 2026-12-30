//! Structural grammar classification tables and pure data contracts.

use super::constants::{self as words, Terminal};
use super::types::{
    ElementClass, NodeProperty, PatternAxis, PatternError, WrittenClause, WrittenComparison,
    WrittenExtent, WrittenExtractClause, WrittenExtractColumn, WrittenOrBranches, WrittenPattern,
    WrittenSuppression,
};
use crate::query_tokens::types::{ByteOffset, WordText};

/// Closed policy decision controlling whether a grammar construct is permitted.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::pattern) enum PolicyDecision {
    /// Construct is permitted by this policy.
    Permit,
    /// Construct is forbidden by this policy.
    Forbid,
}

/// Static policy values controlling whether inline `where` accepts arbitrary fact predicates
/// (nested shapes permit them; root `where` lowers them into clause-level `conditions`).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::pattern) struct FactPolicy {
    /// Whether arbitrary inline facts and joins are permitted in this shape context.
    pub(in crate::pattern) inline_facts: PolicyDecision,
    /// Whether encountering a `capture` property stops subsequent inline property parsing.
    pub(in crate::pattern) stop_after_capture: PolicyDecision,
}

/// Nested shape policy: permits inline fact predicates and joins.
pub(in crate::pattern) const ALLOW_INLINE_FACTS: FactPolicy = FactPolicy {
    inline_facts: PolicyDecision::Permit,
    stop_after_capture: PolicyDecision::Forbid,
};

/// Root shape policy: defers open fact predicates to clause-level `conditions`.
pub(in crate::pattern) const CLAUSE_ONLY_FACTS: FactPolicy = FactPolicy {
    inline_facts: PolicyDecision::Forbid,
    stop_after_capture: PolicyDecision::Permit,
};

/// A single delimiter in the structural grammar.
#[derive(Clone, Copy)]
pub(in crate::pattern) struct Punctuation(pub(in crate::pattern) char);

/// Element class keywords ordered before the default `node` class.
pub(in crate::pattern) const CLASS_KEYWORDS: &[(Terminal, ElementClass)] = &[
    (words::TOKEN, ElementClass::Token),
    (words::ELEMENT, ElementClass::Element),
    (words::FILE, ElementClass::File),
    (words::LINE_CLASS, ElementClass::Line),
];

/// Compound comparison keywords that accept an optional `not` prefix.
pub(in crate::pattern) const COMPOUND_PREDICATES: &[Terminal] =
    &[words::STARTS_WITH, words::ENDS_WITH, words::GLOB];

/// Axis keyword pairs ordered for deterministic keyword probing.
pub(in crate::pattern) const AXIS_KEYWORDS: &[(Terminal, PatternAxis)] = &[
    (words::HAS, PatternAxis::Has),
    (words::CONTAINS_SELF, PatternAxis::ContainsSelf),
    (words::CONTAINS, PatternAxis::Contains),
    (words::AFTER, PatternAxis::After),
    (words::PARENT, PatternAxis::Parent),
    (words::NEAREST, PatternAxis::Nearest),
    (words::ANCESTOR, PatternAxis::Ancestor),
    (words::BEFORE, PatternAxis::Before),
    (words::NEXT, PatternAxis::Next),
    (words::PREV, PatternAxis::Prev),
    (words::PRIOR, PatternAxis::Prior),
    (words::LEADING, PatternAxis::Leading),
    (words::DECLARATION, PatternAxis::Declaration),
    (words::SHADOWED, PatternAxis::Shadowed),
];

/// Classification of whether a property name is reserved or open to provider facts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::pattern) enum PropertyClass {
    /// Built-in lexical/structural node property (`text`, `source`, `op`, `matches`, `excludes`, `capture`).
    Reserved,
    /// Open provider-supplied fact property.
    Open,
}

impl From<&str> for PropertyClass {
    fn from(name: &str) -> Self {
        if name == words::TEXT.0
            || name == words::SOURCE.0
            || name == words::OP.0
            || name == words::MATCHES.0
            || name == words::EXCLUDES.0
            || name == words::CAPTURE.0
        {
            Self::Reserved
        } else {
            Self::Open
        }
    }
}

/// Polarity of a negated or positive predicate operator.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::pattern) enum Polarity {
    /// Positive match (`in`, `starts_with`, `ends_with`).
    Positive,
    /// Negated match (`not in`, `not starts_with`, `not ends_with`).
    Negated,
}

/// Direction of a lexical affix predicate.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::pattern) enum AffixKind {
    /// Prefix test (`starts_with`).
    Prefix,
    /// Suffix test (`ends_with`).
    Suffix,
}

/// Output clause mode (`emit` vs `exclude`).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::pattern) enum ClauseOutput {
    /// Positive finding emission.
    Emit,
    /// Set-difference exclusion.
    Exclude,
}

/// Classification of whether a `|` starts a new disjunctive branch or another kind alternative.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::pattern) enum BranchBoundary {
    /// Start a new disjunctive pattern branch.
    NewBranch,
    /// Continue the current kind union (`a | b`).
    KindAlternative,
}

/// Top-level declaration keyword (`pattern`, `step`, or `const`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::pattern) enum DeclarationKind {
    /// Structural pattern alias.
    Pattern,
    /// Wrapper step alias.
    Step,
    /// Constant string-set alias.
    Const,
}

impl From<DeclarationKind> for Terminal {
    fn from(kind: DeclarationKind) -> Self {
        match kind {
            DeclarationKind::Pattern => words::PATTERN,
            DeclarationKind::Step => words::STEP,
            DeclarationKind::Const => words::CONST,
        }
    }
}

/// Parsed comment-directive policy payload (`rules`, `directive`, `entry`).
pub(in crate::pattern) struct ParsedCommentSpec {
    /// Rule identifiers matched by the directive list.
    pub(in crate::pattern) rules: Box<[WordText]>,
    /// Anchored directive regex over the comment body.
    pub(in crate::pattern) directive: WordText,
    /// Per-entry capture regex over the directive list.
    pub(in crate::pattern) entry: WordText,
}

/// Whether a `where` clause has already recorded a `capture` property.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::pattern) enum CaptureSeen {
    /// No `capture` property has been parsed yet.
    Absent,
    /// A `capture` property has already been parsed on this shape.
    Present,
}

impl From<&[NodeProperty]> for CaptureSeen {
    fn from(properties: &[NodeProperty]) -> Self {
        if properties
            .iter()
            .any(|prop| matches!(prop, NodeProperty::Capture(_)))
        {
            Self::Present
        } else {
            Self::Absent
        }
    }
}

/// Parsed trailing output attached to one `match` head (`extract`, `emit`, or `exclude`).
pub(in crate::pattern) enum ClauseOutputSpec {
    /// Stage-1 table extraction (`extract relation(cols...)`).
    Extract {
        /// Optional suppression attached to this extraction.
        suppression: WrittenSuppression,
        /// Target relation name.
        relation: WordText,
        /// Extracted column expressions.
        columns: Vec<WrittenExtractColumn>,
    },
    /// Stage-1 diagnostic emission or exclusion (`emit` / `exclude`).
    Match {
        /// Emitted binding name.
        emit: WordText,
        /// Relative range extent.
        extent: WrittenExtent,
        /// Optional suppression attached to this clause.
        suppression: WrittenSuppression,
    },
}

/// Shared Stage-1 `match` head moved into the final output spec and cloned only for fan-out.
#[derive(Clone)]
pub(in crate::pattern) struct MatchHead {
    /// Structural root pattern.
    pub(in crate::pattern) root: WrittenPattern,
    /// Clause-level `where` conjunctions.
    pub(in crate::pattern) conditions: Vec<WrittenComparison>,
    /// Clause-level parenthesized `where (... or ...)` groups.
    pub(in crate::pattern) or_groups: Vec<WrittenOrBranches>,
}

/// Co-accumulated Stage-1 `match` and `extract` clauses parsed for one RyoQL program.
pub(in crate::pattern) struct ProgramClauses {
    /// Stage-1 structural `match` clauses emitting or excluding spans.
    pub(in crate::pattern) match_clauses: Vec<WrittenClause>,
    /// Stage-1 structural `match` clauses extracting typed summary rows into named relations.
    pub(in crate::pattern) extract_clauses: Vec<WrittenExtractClause>,
}

/// Outcome of probing an `emit` or `exclude` output keyword in a `match` clause.
pub(in crate::pattern) enum OutputKeyword {
    /// Neither `emit` nor `exclude` was present at the cursor.
    Absent,
    /// Matched `emit` or `exclude` keyword.
    Present(ClauseOutput),
}

impl From<ByteOffset> for PatternError {
    fn from(offset: ByteOffset) -> Self {
        Self::Rule(offset)
    }
}
