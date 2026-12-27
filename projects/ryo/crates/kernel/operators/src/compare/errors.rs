//! Compilation and execution error contracts for Stage-2 `compare` and Stage-1 `extract`.

use crate::direct_match::errors::DirectCompileError;
use thiserror::Error;

/// Compile-time failure when lowering Stage-2 `ComparePlan`s or Stage-1 `ExtractPlan`s.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum CompareCompileError {
    /// Multi-relation join or correlated subquery has no non-constant equi-join key (Cartesian scan forbidden).
    #[error("unbounded non-equi or constant-key Cartesian join is forbidden")]
    UnboundedJoin,
    /// A regex or glob pattern in a `compare` or `extract` plan failed validation or compilation.
    #[error("invalid regex or glob pattern in compare or extract plan")]
    InvalidRegex,
    /// Stage-1 `direct_match` compilation rejected an `extract` matcher.
    #[error("stage-1 extract compilation failed: {0}")]
    DirectCompile(DirectCompileError),
    /// A `compare` clause declared zero bindings.
    #[error("compare clause requires at least one relation binding")]
    EmptyBindings,
    /// An `extract` clause referenced a relation absent from `ExtractPlan::schemas` or mismatched width.
    #[error("unknown or mismatched relation reference in extract plan")]
    UnknownRelation,
    /// Two schemas in an `ExtractPlan` declared the same relation name.
    #[error("duplicate relation declaration in extract plan")]
    DuplicateRelation,
    /// An `extract` plan attempted to define a reserved built-in relation name such as `files`.
    #[error("reserved built-in relation name in extract plan")]
    ReservedRelation,
    /// An `extract` column used an expression unsupported in scalar projection.
    #[error("unsupported expression in extract projection column")]
    UnsupportedExtractExpr,
    /// A tuple expression was used where a scalar cell or key is required.
    #[error("unsupported tuple-to-scalar conversion in compare plan")]
    UnsupportedTupleConversion,
}

impl From<DirectCompileError> for CompareCompileError {
    fn from(err: DirectCompileError) -> Self {
        Self::DirectCompile(err)
    }
}

/// Runtime failure during Stage-2 `CompareProgram` execution.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum CompareExecError {
    /// Column index exceeded the row width of a supplied `RelationTable`.
    #[error("column index out of bounds in relation table")]
    ColumnOutOfBounds,
    /// Emit anchor column contained an incompatible cell variant.
    #[error("invalid anchor cell type")]
    InvalidAnchorCell,
    /// Caller supplied two `RelationTable`s with the same relation name.
    #[error("duplicate relation table supplied to compare executor")]
    DuplicateRelation,
    /// Caller omitted a relation table required by the compiled `CompareProgram`.
    #[error("missing required relation table in compare executor")]
    MissingRelation,
    /// Required prebuilt SCC index was missing at cycle probe time (internal invariant failure).
    #[error("missing prebuilt SCC index for cyclic predicate")]
    MissingSccIndex,
    /// A tuple value reached a scalar cell or hash-key conversion site.
    #[error("unsupported tuple-to-scalar conversion at runtime")]
    UnsupportedTupleConversion,
    /// An extracted row targeted a relation index outside `ExtractProgram::relations`.
    #[error("extracted row referenced an out-of-bounds relation index")]
    InvalidRelationIndex,
    /// A degenerate runtime join bucket or intermediate row product exceeded the safe execution budget.
    #[error("Stage-2 join or residual bucket probe exceeded bounded work budget")]
    JoinExplosion,
}
