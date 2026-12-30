//! Exhaustive typed compile-time errors emitted by the Ryo Query Builder.

use super::types::{ColumnName, KindName, QueryCaptureName, QueryFieldName, QueryRelationName};
use crate::compare_plan::errors::ComparePlanError;
use crate::pattern_plan::types::PatternFault;
use ryo_relations::description::types::SyntaxProperty;
use thiserror::Error;

/// Failure when validating or lowering a typed `QuerySpec` or `MultiQuerySpec`.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum QueryBuildError {
    /// Query contained no arms or its first arm was an exclusion rather than an emission.
    #[error("query must start with at least one emit arm")]
    MissingEmitArm,
    /// Unknown syntax kind for the bound language vocabulary.
    #[error("unknown syntax kind: {}", .0.as_ref())]
    UnknownKind(KindName),
    /// Unknown child field for the bound language vocabulary.
    #[error("unknown syntax field: {}", .0.as_ref())]
    UnknownField(QueryFieldName),
    /// Root `Node` or `Element` anchor must specify concrete syntax kinds (wildcard roots are forbidden).
    #[error("root node or element anchor requires explicit syntax kinds")]
    WildcardRootForbidden,
    /// Operator spelling list was empty or contained an operator not in the language's fixed vocabulary.
    #[error("invalid or unknown operator spelling")]
    InvalidOperator,
    /// Duplicate capture binding name within one clause.
    #[error("duplicate capture binding: {}", .0.as_ref())]
    DuplicateCapture(QueryCaptureName),
    /// Referenced capture binding was not bound in the clause or escaped a negated/counted edge.
    #[error("unbound or out-of-scope capture: {}", .0.as_ref())]
    UnboundCapture(QueryCaptureName),
    /// Anchor attached multiple `Capture` regex patterns or an invalid singleton test combination.
    #[error("conflicting or duplicate capture regex on a single anchor")]
    ConflictingCapturePattern,
    /// Element/edge combination violated structural navigation rules (e.g., child of token or non-line edge from line).
    #[error("invalid element or navigation edge combination")]
    InvalidStructure,
    /// Value or comparison violated compile-time scalar domain typing rules.
    #[error("invalid scalar expression or comparison")]
    InvalidExpression,
    /// Numeric argument exceeded the operand representation or violated one-based line bounds.
    #[error("numeric operand out of range")]
    OutOfRange,
    /// Comment directive regex lacked an action capture group or failed syntax compilation.
    #[error("invalid comment directive grammar")]
    InvalidDirectiveGrammar,
    /// Provider does not support the requested `SyntaxProperty`.
    #[error("syntax property `{0:?}` is not supported by this provider")]
    UnsupportedProperty(SyntaxProperty),
    /// Stage-1 `Token` or `Line` root lacked a physical indexable discriminator.
    #[error("unkinded lexical root lacks any indexable physical discriminator")]
    UnindexableRoot,
    /// Unbounded or Cartesian scan or Stage-2 non-equi/constant-key join was rejected.
    #[error("unbounded or Cartesian scan/join is forbidden")]
    UnboundedScanOrJoin,
    /// Invalid regex or glob pattern literal.
    #[error("invalid regex or glob pattern")]
    InvalidPattern,
    /// Extract clause targeted reserved built-in relation (`files`) or conflicted with hosted/extracted schemas.
    #[error("invalid or conflicting relation schema: {}", .0.as_ref())]
    InvalidRelation(QueryRelationName),
    /// Duplicate or unknown column in an extract or compare clause.
    #[error("invalid or duplicate column: {}", .0.as_ref())]
    InvalidColumn(ColumnName),
    /// Underlying pattern lowering fault from the canonical finalizer.
    #[error("canonical pattern finalization failed: {0:?}")]
    Pattern(PatternFault),
    /// Underlying multi-stage admission fault from the canonical admitter.
    #[error("canonical multi-stage admission failed: {0}")]
    Compare(ComparePlanError),
}
