//! Internal helper types for predicate canonicalization.

use rustc_hash::FxHashMap;
use ryo_operators::compare::types::AliasName;
use ryo_operators::compare::types::ExpressionColumn;
use ryo_operators::compare::types::LiteralText;
use ryo_operators::compare::types::PlanConstant;
use ryo_operators::compare::types::PlanExpression;
use ryo_operators::compare::types::SourceAlias;
use ryo_operators::operator_catalog::types::SelectArguments;
use ryo_operators::steps::types::StepNumber;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::ColumnName;
use ryo_table::table::types::Count;
use ryo_table::table::types::ShapeColumn;

/// Policy governing how [`ryo_operators::compare::types::SourceAlias::Unwritten`] column references are handled
/// during single-source `Select` canonicalization.
#[derive(Clone, Copy)]
pub(super) enum UnwrittenMode<'a> {
    /// Normalize `Unwritten` names present in `Shape` to `$0`, keeping missing names `Unwritten`.
    CheckedShape(&'a Shape),
    /// Fail closed: keep every `Unwritten` name unchanged when no source shape is available.
    PreserveAll,
    /// Normalize all `Unwritten` names to `$0` strictly for merge-key alpha-equivalence.
    NormalizeForKey,
}

/// Extracted equality or membership text disjunct targeting one column.
pub(super) struct ColTextDisjunct<'a> {
    /// Target column expression.
    pub column: &'a ExpressionColumn,
    /// Matched literal texts.
    pub texts: Vec<LiteralText>,
}

/// Accumulated text literals for one column inside a pure disjunction.
pub(super) struct ColTextGroup {
    /// Target column expression.
    pub column: ExpressionColumn,
    /// Accumulated literal texts.
    pub texts: Vec<LiteralText>,
    /// Number of disjuncts targeting this column.
    pub count: Count,
}

/// Allowed references for one traversal of a predicate or a select body.
pub(super) enum ColumnScope<'a> {
    /// The source alias or an unqualified reference.
    Source(&'a SourceAlias),
    /// A column in the source shape.
    Shape(&'a SourceAlias, &'a [ShapeColumn]),
    /// A column exported by a helper projection.
    Projection(&'a SourceAlias, &'a FxHashMap<ColumnName, ColumnName>),
    /// Original scan columns visible to a consumer.
    Scan(&'a SelectArguments, StepNumber, &'a [ColumnName]),
}

/// Substitution applied to each column in an expression.
pub(super) enum ColumnRewrite<'a> {
    /// Map projected column names back to the base.
    Names(&'a FxHashMap<ColumnName, ColumnName>),
    /// Rename a single source while preserving literal fallbacks.
    Single(&'a SourceAlias, &'a SourceAlias, UnwrittenMode<'a>),
    /// Rename distinct explicit sources in a join.
    Join(&'a FxHashMap<AliasName, SourceAlias>),
}

/// Relative ordering of constant variants in canonical predicates.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct ConstantRank(pub u8);

/// Relative ordering of expression variants in canonical predicates.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct ExpressionRank(pub u8);

impl From<&PlanConstant> for ConstantRank {
    /// Stable ordering of constant variants in canonical predicates.
    fn from(constant: &PlanConstant) -> Self {
        ConstantRank(match constant {
            PlanConstant::Absent => 0_u8,
            PlanConstant::Number(_) => 1_u8,
            PlanConstant::Text(_) => 2_u8,
            PlanConstant::List(_) => 3_u8,
            PlanConstant::Map(_) => 4_u8,
        })
    }
}

impl From<&PlanExpression> for ExpressionRank {
    /// Stable ordering of expression variants in canonical predicates.
    fn from(expr: &PlanExpression) -> Self {
        ExpressionRank(match expr {
            PlanExpression::Column(_) => 0_u8,
            PlanExpression::Literal(_) => 1_u8,
            PlanExpression::Number(_) => 2_u8,
            PlanExpression::List(_) => 3_u8,
            PlanExpression::Compare(_) => 4_u8,
            PlanExpression::In(_) => 5_u8,
            PlanExpression::NotIn(_) => 6_u8,
            PlanExpression::Call(_) => 7_u8,
            PlanExpression::Not(_) => 8_u8,
            PlanExpression::And(_) => 9_u8,
            PlanExpression::Or(_) => 10_u8,
        })
    }
}
