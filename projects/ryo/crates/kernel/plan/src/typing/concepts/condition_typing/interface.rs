//! Filter conditions, scalar operand typing, function arity, and closed vocabulary checks.

use crate::typing::errors::TypingError;
use crate::typing::types::{JoinSideAlias, OperandKind, SideColumn, TypingState};
use ryo_relations::description::types::ColumnDescription;
use ryo_ryoql::query_syntax::types::Condition;
use ryo_ryoql::query_syntax::types::WrittenApplied;
use ryo_ryoql::query_syntax::types::WrittenOperand;

/// Validate filters and infer scalar operand kinds.
pub trait ConditionTypingServicePort {
    /// Type every condition in a `where` clause (preserving `NegatedCondition` on judge).
    ///
    /// # Errors
    /// Returns a refusal when a predicate references an unknown operand or compares incompatible kinds.
    fn check_conditions(
        &self,
        state: &TypingState<'_>,
        conditions: &[Condition],
        fields: &[ColumnDescription],
        sides: &[SideColumn<'_>],
        known_aliases: &[JoinSideAlias<'_>],
    ) -> Result<(), TypingError>;

    /// Resolve an operand's kind.
    ///
    /// # Errors
    /// Returns a refusal when the operand has no valid type in this scope.
    fn type_operand(
        &self,
        state: &TypingState<'_>,
        operand: &WrittenOperand,
        fields: &[ColumnDescription],
        sides: &[SideColumn<'_>],
        known_aliases: &[JoinSideAlias<'_>],
    ) -> Result<OperandKind, TypingError>;

    /// Validate function arity and text-typed arguments.
    ///
    /// # Errors
    /// Returns a refusal when a function or one of its arguments is invalid.
    fn type_applied(
        &self,
        state: &TypingState<'_>,
        applied: &WrittenApplied,
        fields: &[ColumnDescription],
        sides: &[SideColumn<'_>],
        known_aliases: &[JoinSideAlias<'_>],
    ) -> Result<OperandKind, TypingError>;
}
