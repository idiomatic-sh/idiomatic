//! Evaluate scalar cells against the selected worker's actual symbols and paths.
use crate::compare::schema::{DynamicPatternScope, DynamicPatternSlot, ScalarCell, WordSpelling};
use crate::compare::types::{
    AnswerScope, BoundComparison, Comparator, Function, PredicateOutcome, Scalar,
};
use ryo_table::table::types::CellKind;

/// Resolve, order and test values without passing the dictionary between operations.
pub(crate) trait ScalarEvaluationServicePort {
    /// Compare two evaluated cells according to the authored comparator and source kinds.
    fn compare_cells(
        &mut self,
        op: Comparator,
        left_term: &Scalar,
        right_term: &Scalar,
        left_value: ScalarCell,
        right_value: ScalarCell,
    ) -> ScalarCell;
    /// Evaluate `Scalar::MemberSet` using the O(1)/O(log B) bitset on matching kinds and exact fallback otherwise.
    fn evaluate_member_set(
        &mut self,
        subject: ScalarCell,
        set_kind: CellKind,
        set: &crate::compare::types::SymbolSet,
        membership: crate::compare::types::Membership,
    ) -> ScalarCell;
    /// Evaluate a pre-bound predicate test against an already evaluated cell.
    fn test_scalar(
        &mut self,
        test: &BoundComparison,
        value: ScalarCell,
        scope: AnswerScope,
        answers: Option<&mut crate::compare::types::AnswerBank>,
    ) -> ScalarCell;
    /// Resolve the dynamic-pattern cache slot for `right` when it carries a `TextId`, syncing `answers`.
    fn lookup_dynamic_pattern_slot(
        &mut self,
        function: Function,
        right: ScalarCell,
        answers: &mut crate::compare::types::AnswerBank,
    ) -> Option<DynamicPatternSlot>;
    /// Evaluate `left` against a dynamic pattern already stored in `answers`, updating the last-file memo.
    fn eval_cached_dynamic_pattern(
        &mut self,
        answers: &mut crate::compare::types::AnswerBank,
        key: crate::compare::types::DynamicPatternKey,
        scope: DynamicPatternScope,
        left: ScalarCell,
    ) -> Option<ScalarCell>;
    /// Apply a fixed predicate after retaining the actual row's cell domain.
    fn matched(&mut self, value: ScalarCell, test: &BoundComparison) -> PredicateOutcome;
    /// Render the signed cell domain exactly as the native executor does.
    fn spelling(&mut self, value: ScalarCell) -> WordSpelling<'_>;
    /// Compare two present words using their signed, textual or positional domains.
    fn compare(&mut self, left: ScalarCell, right: ScalarCell) -> Option<std::cmp::Ordering>;
}
