//! Error contract for parameter binding, Stage-1 extraction planning, and Stage-2 comparison planning.

use crate::pattern_plan::types::PatternFault;
use ryo_relations::description::types::SyntaxProperty;
use ryo_ryoql::pattern::types::PatternError;
use ryo_ryoql::query_tokens::types::WordText;
use thiserror::Error;

/// Failure when validating or lowering a parameterized, multi-stage, or Stage-2 RyoQL query.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum ComparePlanError {
    /// Syntax error in the RyoQL source.
    #[error("syntax error in query")]
    Syntax(PatternError),
    /// Structural lowering error in a Stage-1 `match` or `extract` clause.
    #[error("structural pattern fault")]
    Pattern(PatternFault),
    /// Two `param` declarations share the same name.
    #[error("duplicate parameter declaration: {}", .0.as_ref())]
    DuplicateParam(WordText),
    /// A declared `param` had no value in `ParameterBindings`.
    #[error("missing parameter binding: {}", .0.as_ref())]
    MissingParam(WordText),
    /// A `$name` reference named an undeclared parameter.
    #[error("undeclared parameter reference: {}", .0.as_ref())]
    UndeclaredParam(WordText),
    /// A parameter binding or `$name` usage did not match its declared `ParamType`.
    #[error("parameter type mismatch: {}", .0.as_ref())]
    ParamTypeMismatch(WordText),
    /// Two `extract` clauses or an `extract` and hosted schema disagree on a relation's columns.
    #[error("relation schema mismatch: {}", .0.as_ref())]
    SchemaMismatch(WordText),
    /// An `extract` clause attempted to define a reserved built-in relation name such as `files`.
    #[error("reserved built-in relation name: {}", .0.as_ref())]
    ReservedRelation(WordText),
    /// Duplicate relation schemas were supplied or an extract collided with a hosted relation.
    #[error("duplicate relation declaration: {}", .0.as_ref())]
    DuplicateRelation(WordText),
    /// Two columns in one `extract` or `emit` list share the same name.
    #[error("duplicate column name: {}", .0.as_ref())]
    DuplicateColumn(WordText),
    /// Two bindings in one `compare` clause share the same alias.
    #[error("duplicate binding alias: {}", .0.as_ref())]
    DuplicateAlias(WordText),
    /// A `compare`, `not exists`, `count`, or `cyclic` clause referenced an unknown relation.
    #[error("unknown relation: {}", .0.as_ref())]
    UnknownRelation(WordText),
    /// A column read or `emit` referenced an unknown binding alias.
    #[error("unknown binding alias: {}", .0.as_ref())]
    UnknownAlias(WordText),
    /// A column read, `cyclic`, `distinct`, or `emit` referenced an unknown column.
    #[error("unknown column: {}", .0.as_ref())]
    UnknownColumn(WordText),
    /// An expression, operator, or emit anchor violated Stage-2 cell typing rules.
    #[error("invalid Stage-2 expression or comparison")]
    InvalidExpression,
    /// A regex or glob literal failed syntax validation or compilation.
    #[error("invalid regex or glob pattern: {}", .0.as_ref())]
    InvalidRegex(WordText),
    /// Multi-relation `compare` join or correlated subquery lacked a non-constant equi-join key.
    #[error("unbounded non-equi or constant-key Cartesian join is forbidden")]
    UnboundedJoin,
    /// A `const` definition referenced in Stage-2 was undefined or invalid.
    #[error("unknown constant definition: {}", .0.as_ref())]
    UnknownConst(WordText),
    /// An `extract` clause contained an unsupported or non-scalar column expression.
    #[error("invalid extract column expression: {}", .0.as_ref())]
    InvalidExtractColumn(WordText),
    /// `lower_with_params` was called on a query with no Stage-1 `match ... emit` clause.
    #[error("query has no Stage-1 match emission clause")]
    MissingMatchClause,
    /// A Stage-1 match or extract clause demands a `SyntaxProperty` unsupported by the provider.
    #[error("syntax property `{0:?}` is not supported by this provider")]
    UnsupportedProperty(SyntaxProperty),
    /// A Stage-1 wildcard or flat `line`/`token _` clause lacks any indexable physical discriminator.
    #[error("unkinded flat or wildcard clause lacks any indexable physical discriminator")]
    UnindexableClause,
}

impl From<PatternError> for ComparePlanError {
    fn from(err: PatternError) -> Self {
        Self::Syntax(err)
    }
}

impl From<PatternFault> for ComparePlanError {
    fn from(fault: PatternFault) -> Self {
        Self::Pattern(fault)
    }
}
