//! Typed contracts for parameter bindings, Stage-1 `ExtractPlan`, Stage-2 `ComparePlan`, and `ValidatedQuery`.

mod lifecycle;

use crate::pattern_plan::types::{Comparison, MatchClause, MatchPlan, MatchValue};
use ryo_relations::cells::types::Integer;
use ryo_ryoql::pattern::types::ParamDefinition;
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;
use std::collections::BTreeMap;

/// Typed static parameter value substituted at plan/bind time.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ParamValue {
    /// UTF-8 string value bound to a `text` parameter.
    Text(WordText),
    /// Signed 64-bit integer bound to a `number` parameter.
    Number(Integer),
    /// Non-empty or empty list of UTF-8 strings bound to a `list<text>` parameter.
    TextList(Vec<WordText>),
    /// List of signed 64-bit integers bound to a `list<number>` parameter.
    NumberList(Vec<Integer>),
}

/// Caller-supplied static bindings for declared `param` entries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParameterBindings(pub BTreeMap<WordText, ParamValue>);

impl ParameterBindings {
    /// Create an empty set of parameter bindings.
    #[must_use]
    pub const fn empty() -> Self {
        Self(BTreeMap::new())
    }

    /// Bind a `text` parameter.
    pub fn bind_text(&mut self, name: &str, value: &str) {
        drop(self.0.insert(
            WordText::from(name),
            ParamValue::Text(WordText::from(value)),
        ));
    }

    /// Bind a `number` parameter.
    pub fn bind_number(&mut self, name: &str, value: i64) {
        drop(self.0.insert(
            WordText::from(name),
            ParamValue::Number(Integer::from(value)),
        ));
    }

    /// Bind a `list<text>` parameter.
    pub fn bind_text_list(&mut self, name: &str, values: &[&str]) {
        drop(self.0.insert(
            WordText::from(name),
            ParamValue::TextList(values.iter().map(|item| WordText::from(*item)).collect()),
        ));
    }

    /// Bind a `list<number>` parameter.
    pub fn bind_number_list(&mut self, name: &str, values: &[i64]) {
        drop(self.0.insert(
            WordText::from(name),
            ParamValue::NumberList(values.iter().copied().map(Integer::from).collect()),
        ));
    }
}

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

impl ExtractPlan {
    /// Create an empty extraction plan with no clauses or schemas.
    #[must_use]
    pub const fn empty() -> Self {
        Self {
            clauses: Vec::new(),
            schemas: Vec::new(),
        }
    }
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
    pub left: CompareExpr,
    /// Comparison operator.
    pub comparison: Comparison,
    /// Right operand.
    pub right: CompareExpr,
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
}

/// How a `CompareClause` resolves `(file, span)` for each emitted `CompareHit`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CompareEmitAnchor {
    /// Column holds `CompareCell::Span` (supplies `file` and `HitSpan::Range`).
    SpanColumn(CompareColumnRef),
    /// Column holds `CompareCell::File` or `CompareCell::Text` (supplies `file` and `HitSpan::FileOnly`).
    FileColumn(CompareColumnRef),
}

/// One structured output field attached to each `CompareHit`.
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
    /// Structured key-value payload fields emitted per finding.
    pub fields: Vec<CompareEmitField>,
}

/// Complete lowered Stage-2 comparison plan for one rule.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ComparePlan {
    /// Lowered comparison clauses.
    pub clauses: Vec<CompareClause>,
}

impl ComparePlan {
    /// Create an empty comparison plan with no clauses.
    #[must_use]
    pub const fn empty() -> Self {
        Self {
            clauses: Vec::new(),
        }
    }
}

/// Presence of a lowered Stage-1 `MatchPlan` inside a `QueryPlan`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum StageOneMatch {
    /// Query has no `match ... emit/exclude` clauses.
    Absent,
    /// Query has one or more `match ... emit/exclude` clauses.
    Present(Box<MatchPlan>),
}

/// Unified lowered plan for any RyoQL query (Stage-1 match, Stage-1 extract, and/or Stage-2 compare).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct QueryPlan {
    /// Optional Stage-1 direct-match plan (`match ... emit/exclude`).
    pub match_plan: StageOneMatch,
    /// Stage-1 summary extraction plan (`match ... extract`).
    pub extract_plan: ExtractPlan,
    /// Stage-2 cross-file / hosted-relation comparison plan (`compare ... emit`).
    pub compare_plan: ComparePlan,
}

/// Static validation summary produced by `validate_query` without opening any source file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValidatedQuery {
    /// Parameters declared in the query.
    pub params: Vec<ParamDefinition>,
    /// Number of Stage-1 `match ... emit/exclude` clauses.
    pub match_clauses: Count,
    /// Number of Stage-1 `match ... extract` clauses.
    pub extract_clauses: Count,
    /// Number of Stage-2 `compare ... emit` clauses.
    pub compare_clauses: Count,
    /// Relation names produced by Stage-1 `extract` clauses.
    pub extracted_relations: Vec<WordText>,
    /// Relation names referenced by Stage-2 `compare` clauses.
    pub referenced_relations: Vec<WordText>,
}

impl Drop for CompareExpr {
    fn drop(&mut self) {
        lifecycle::drop_compare_expr(self);
    }
}

impl Drop for ComparePredicate {
    fn drop(&mut self) {
        lifecycle::drop_compare_predicate(self);
    }
}
