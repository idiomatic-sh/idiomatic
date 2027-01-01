//! Typed contracts for Stage-1 `ExtractPlan`, Stage-2 `ComparePlan`, and `QueryPlan`.

use crate::pattern_plan::types::{Comparison, MatchClause, MatchPlan, MatchValue};
use ryo_relations::cells::types::Integer;
use ryo_relations::description::types::WordText;
use ryo_relations::table::types::Count;

/// Closed cell domain for Stage-1 extracted columns and hosted relation columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CompareCellType {
    /// UTF-8 string value.
    Text,
    /// Signed 64-bit integer value.
    Number,
    /// Repository-relative logical file path.
    File,
    /// File-qualified byte span (`file`, `start`, `end`).
    Span,
    /// Stage-1 node/token witness identity preserving hit cardinality across Stage-2 deduplication.
    Witness,
}

/// Named column entry inside a hosted or extracted `RelationSchema`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct RelationColumnSchema {
    /// Column name.
    pub name: WordText,
    /// Column value type.
    pub cell_type: CompareCellType,
}

/// Schema of one relation (hosted by the caller or extracted during Stage 1).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct RelationSchema {
    /// Relation name.
    pub name: WordText,
    /// Ordered columns of the relation.
    pub columns: Vec<RelationColumnSchema>,
}

/// Typed column expression projected by one Stage-1 `extract` clause.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ExtractExpr {
    /// Scalar expression (text, number, or file) reusing `MatchValue`.
    Scalar(MatchValue),
    /// File-qualified byte span of one bound capture slot (`f.span`).
    SlotSpan(Count),
    /// File-qualified inclusive hull span across two bound capture slots (`span(a, b)`).
    HullSpan(Count, Count),
    /// File-qualified byte span projected by the clause's canonical `MatchExtent` (`Primary`, `First`, `Line`, `Span`, `Bounds`, `Keyed`).
    EmittedSpan,
    /// Stage-1 node/token witness identity projected alongside `EmittedSpan`.
    WitnessIdentity,
}

/// One named column inside a lowered `ExtractClause`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ExtractColumnPlan {
    /// Output column name.
    pub name: WordText,
    /// Output cell domain.
    pub cell_type: CompareCellType,
    /// Expression computing the cell value from bound Stage-1 slots.
    pub expr: ExtractExpr,
}

/// One lowered Stage-1 extraction clause binding a structural match to a target relation.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ExtractClause {
    /// Validated Stage-1 structural match clause.
    pub matcher: MatchClause,
    /// Target relation name receiving the extracted rows.
    pub relation: WordText,
    /// Ordered projected columns.
    pub columns: Vec<ExtractColumnPlan>,
}

/// Lowered Stage-1 summary extraction plan for one query.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ExtractPlan {
    /// Lowered extraction clauses.
    pub clauses: Vec<ExtractClause>,
    /// Derived relation schemas produced by `clauses`.
    pub schemas: Vec<RelationSchema>,
}

/// Resolved `(binding_index, column_index, cell_type)` coordinate inside a `CompareClause`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CompareColumnRef {
    /// Zero-based binding index (`0..bindings.len()`, or inner binding index inside a subquery).
    pub binding: Count,
    /// Zero-based column index in the referenced relation schema.
    pub column: Count,
    /// Cell domain of the column.
    pub cell_type: CompareCellType,
}

/// Lowered Stage-2 scalar expression.
#[derive(Debug, PartialEq, Eq, Hash)]
pub enum CompareExpr {
    /// Read one column from a bound relation row.
    Column(CompareColumnRef),
    /// Constant UTF-8 string literal.
    Text(WordText),
    /// Constant signed 64-bit integer literal.
    Number(Integer),
    /// Constant list of UTF-8 strings (`in` / `not in`).
    TextSet(Vec<WordText>),
    /// Constant list of signed 64-bit integers (`in` / `not in`).
    NumberSet(Vec<Integer>),
    /// Fixed-arity tuple of scalar expressions.
    Tuple(Vec<Self>),
    /// Fixed-arity constant table of string tuples.
    TupleSet(Vec<Vec<WordText>>),
    /// Concatenate two string expressions.
    Concat(Box<Self>, Box<Self>),
    /// Extract capture group 1 of a regex match on a string expression.
    Capture(Box<Self>, WordText),
    /// Lowercase a string expression.
    Lower(Box<Self>),
    /// Strip an exact prefix from a string expression.
    StripPrefix(Box<Self>, WordText),
    /// Strip an exact suffix from a string expression.
    StripSuffix(Box<Self>, WordText),
    /// Unicode character length of a string expression.
    CharLen(Box<Self>),
    /// Natural sort key of a string expression.
    NaturalKey(Box<Self>),
    /// Checked integer addition.
    Add(Box<Self>, Box<Self>),
    /// Checked integer subtraction.
    Subtract(Box<Self>, Box<Self>),
}

/// Lowered Stage-2 scalar comparison.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CompareComparison {
    /// Left operand.
    pub left_expr: CompareExpr,
    /// Comparison operator.
    pub operator: Comparison,
    /// Right operand.
    pub right_expr: CompareExpr,
}

/// Classification of one scalar equality pair relative to `joined` bindings and `next_binding`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScalarEquiDir {
    /// Does not form a non-constant scalar equi-join key between `joined` and `next_binding`.
    None,
    /// Left expression probes `joined`, right expression builds on `next_binding`.
    LeftProbeRightBuild,
    /// Right expression probes `joined`, left expression builds on `next_binding`.
    RightProbeLeftBuild,
}

/// Distinct-column selector inside a lowered `count(...)` predicate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CompareDistinct {
    /// Count every matching inner row.
    AllRows,
    /// Count distinct values of one column index on the inner relation.
    Column(Count),
}

/// Lowered Stage-2 boolean predicate tree.
#[derive(Debug, PartialEq, Eq, Hash)]
pub enum ComparePredicate {
    /// Always true (unfiltered `compare`, `not exists`, `exists`, or `count`).
    True,
    /// Logical conjunction.
    And(Box<Self>, Box<Self>),
    /// Logical disjunction.
    Or(Box<Self>, Box<Self>),
    /// Scalar comparison.
    Compare(CompareComparison),
    /// Correlated antijoin (`not exists (c in rel where pred)`).
    NotExists {
        /// Relation scanned by the antijoin.
        relation: WordText,
        /// Correlated predicate where inner binding has index `outer_bindings.len()`.
        predicate: Box<Self>,
    },
    /// Correlated semijoin (`exists (c in rel where pred)`).
    Exists {
        /// Relation scanned by the semijoin.
        relation: WordText,
        /// Correlated predicate where inner binding has index `outer_bindings.len()`.
        predicate: Box<Self>,
    },
    /// Correlated group-count predicate (`count(d in rel [distinct col] where pred) <cmp> <rhs>`).
    Count {
        /// Relation aggregated by the group-count.
        relation: WordText,
        /// All rows vs distinct values of one column on the inner relation.
        distinct: CompareDistinct,
        /// Correlated predicate where inner binding has index `outer_bindings.len()`.
        predicate: Box<Self>,
        /// Numeric comparison operator (`=`, `!=`, `<`, `<=`, `>`, `>=`).
        comparison: Comparison,
        /// Right-hand numeric expression evaluated against outer bindings.
        rhs: CompareExpr,
    },
    /// Directed-graph cycle predicate (`cyclic(edge_rel, src_col, dst_col, from_expr, to_expr)`).
    Cyclic {
        /// Edge relation name.
        edge_relation: WordText,
        /// Source vertex column index in `edge_relation`.
        src_column: Count,
        /// Destination vertex column index in `edge_relation`.
        dst_column: Count,
        /// Starting vertex expression evaluated on outer bindings.
        from_expr: CompareExpr,
        /// Target vertex expression evaluated on outer bindings.
        to_expr: CompareExpr,
    },
    /// Directed-graph distinct reachable destination vertex count predicate.
    ReachableCount {
        /// Edge relation name.
        edge_relation: WordText,
        /// Source vertex column index in `edge_relation`.
        src_column: Count,
        /// Destination vertex column index in `edge_relation`.
        dst_column: Count,
        /// Starting vertex expression evaluated on outer bindings.
        from_expr: CompareExpr,
        /// Numeric comparison operator (`=`, `!=`, `<`, `<=`, `>`, `>=`).
        comparison: Comparison,
        /// Right-hand numeric expression evaluated against outer bindings.
        rhs: CompareExpr,
    },
}

/// How a `CompareClause` resolves `(file, span)` for each emitted `EvalHit`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CompareEmitAnchor {
    /// Column holds `EvalCell::Span` (supplies `file` and `HitSpan::Range`).
    SpanColumn(CompareColumnRef),
    /// Column holds `EvalCell::File` or `EvalCell::Text` (supplies `file` and `HitSpan::FileOnly`).
    FileColumn(CompareColumnRef),
}

/// Optional witness identity column preserving Stage-1 cardinality through Stage-2 deduplication.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CompareEmitWitness {
    /// No witness identity column (e.g. hosted or built-in `files` relations).
    Absent,
    /// Column holds `EvalCell::Witness(NodeIdentity)`.
    WitnessColumn(CompareColumnRef),
}

/// One structured output field attached to each `EvalHit`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CompareEmitField {
    /// Output field key.
    pub name: WordText,
    /// Expression computing the field cell value.
    pub expr: CompareExpr,
}

/// One bound relation inside a lowered `CompareClause`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CompareBindingPlan {
    /// Written alias name.
    pub alias: WordText,
    /// Target relation name.
    pub relation: WordText,
}

/// One lowered Stage-2 comparison clause.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CompareClause {
    /// Bound relations in declaration order (`0..bindings.len()`).
    pub bindings: Vec<CompareBindingPlan>,
    /// Lowered predicate tree.
    pub predicate: ComparePredicate,
    /// Primary finding anchor supplying `(file, span)`.
    pub anchor: CompareEmitAnchor,
    /// Optional witness identity column preserving Stage-1 cardinality through deduplication.
    pub witness: CompareEmitWitness,
    /// Structured key-value payload fields emitted per finding.
    pub fields: Vec<CompareEmitField>,
}

/// Complete lowered Stage-2 comparison plan for one rule.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ComparePlan {
    /// Lowered comparison clauses.
    pub clauses: Vec<CompareClause>,
}

/// Presence of a lowered Stage-1 `MatchPlan` inside a `QueryPlan`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum StageOneMatch {
    /// Query has no `match ... emit/exclude` clauses.
    Absent,
    /// Query has one or more `match ... emit/exclude` clauses.
    Present(Box<MatchPlan>),
}

/// Unified lowered plan for any query (Stage-1 match, Stage-1 extract, and/or Stage-2 compare).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct QueryPlan {
    /// Optional Stage-1 direct-match plan (`match ... emit/exclude`).
    pub match_plan: StageOneMatch,
    /// Stage-1 summary extraction plan (`match ... extract`).
    pub extract_plan: ExtractPlan,
    /// Stage-2 cross-file / hosted-relation comparison plan (`compare ... emit`).
    pub compare_plan: ComparePlan,
}

/// Ordered batch of lowered unified `QueryPlan`s produced by pack lowering.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct QueryPlans(pub Vec<QueryPlan>);
