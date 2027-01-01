//! Exhaustive typed compile-time errors emitted by the Ryo Query Builder.

use super::schema::{ColumnName, QueryRelationName};
use super::types::{AstFieldName, CaptureName, KindName};
use crate::pattern_plan::types::PatternFault;
use ryo_relations::description::types::SyntaxProperty;
use ryo_relations::table::types::Count;
use thiserror::Error;

/// Pack-level query build failure attributing the exact failing rule ordinal and build error.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
#[error("rule {} failed to build: {error}", .rule_index.0)]
pub struct QueryPackBuildError {
    /// Zero-based index of the failing rule in the submitted pack slice.
    pub rule_index: Count,
    /// Underlying query build error for that rule.
    #[source]
    pub error: QueryBuildError,
}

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
    UnknownField(AstFieldName),
    /// Root `Node` or `Element` anchor must specify concrete syntax kinds (wildcard roots are forbidden).
    #[error("root node or element anchor requires explicit syntax kinds")]
    WildcardRootForbidden,
    /// Root `Node`, `Element`, or `Auto` anchor cannot use negated kind exclusion (`KindSelection::Except`).
    #[error("root node, element, or auto anchor cannot use negated kind exclusion")]
    ExceptRootForbidden,
    /// `Nearest` edge nested unbounded descendant/sibling scans or targeted a grammar root.
    #[error("nearest edge cannot nest unbounded descendant/sibling scans or target a grammar root")]
    NearestNestingForbidden,
    /// Unselective root walked upward into a descendant or unkeyed multi-valued fan-out.
    #[error(
        "unselective root cannot walk upward into a descendant or unkeyed multi-valued fan-out"
    )]
    UpThenFanOutForbidden,
    /// Unkeyed `After`/`Before` sibling scan exceeded O(1) positional bounds.
    #[error("unkeyed after/before sibling scan is forbidden without an equality key or O(1) bound")]
    UnkeyedSiblingScanForbidden,
    /// Nested unkeyed `Descendant` scan inside another unkeyed `Descendant` scan is forbidden.
    #[error("nested unkeyed descendant scan inside another unkeyed descendant scan is forbidden")]
    NestedDescendantScanForbidden,
    /// Multiple unkeyed `Descendant` scans on a single shape are forbidden.
    #[error("multiple unkeyed descendant scans on a single shape are forbidden")]
    UnboundedMultiDescendantForbidden,
    /// Operator spelling list was empty or contained an operator not in the language's fixed vocabulary.
    #[error("invalid or unknown operator spelling")]
    InvalidOperator,
    /// Duplicate capture binding name within one clause.
    #[error("duplicate capture binding: {}", .0.as_ref())]
    DuplicateCapture(CaptureName),
    /// Referenced capture binding was not bound in the clause or escaped a negated/counted edge.
    #[error("unbound or out-of-scope capture: {}", .0.as_ref())]
    UnboundCapture(CaptureName),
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
}
