//! Evaluate scalar cells against the selected worker's actual symbols and paths.
use crate::compare::concepts::scalar_evaluation::interface::ScalarEvaluationServicePort;
use crate::compare::schema::{DynamicPatternScope, DynamicPatternSlot, ScalarCell, WordSpelling};
use crate::compare::types::{
    AnswerBank, AnswerScope, BoundComparison, Comparator, DynamicPatternKey, Function, Membership,
    Scalar, SymbolSet,
};
use crate::operator_catalog::errors::OperatorFault;
use ryo_symbols::lookup::types::{TextBytes, TextId};
use ryo_table::table::types::CellKind;
use std::cmp::Ordering;

/// Native single-cell operations used by the row and file evaluator.
pub(crate) trait ScalarValuesServicePort: ScalarEvaluationServicePort {
    /// Probe the pattern cache or compile the requested dynamic spelling on a miss.
    ///
    /// # Errors
    /// Returns the original binding or evaluation error for invalid operands.
    fn evaluate_dynamic_pattern(
        &mut self,
        function: Function,
        left: ScalarCell,
        right: ScalarCell,
        answers: &mut AnswerBank,
    ) -> Result<ScalarCell, OperatorFault>;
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
        set: &SymbolSet,
        membership: Membership,
    ) -> ScalarCell;
    /// Evaluate a pre-bound predicate test against an already evaluated cell.
    fn test_scalar(
        &mut self,
        test: &BoundComparison,
        value: ScalarCell,
        scope: AnswerScope,
        answers: Option<&mut AnswerBank>,
    ) -> ScalarCell;
    /// Resolve the dynamic-pattern cache slot for `right` when it carries a `TextId`, syncing `answers`.
    fn lookup_dynamic_pattern_slot(
        &mut self,
        function: Function,
        right: ScalarCell,
        answers: &mut AnswerBank,
    ) -> Option<DynamicPatternSlot>;
    /// Evaluate `left` against a dynamic pattern already stored in `answers`, updating the last-file memo.
    fn eval_cached_dynamic_pattern(
        &mut self,
        answers: &mut AnswerBank,
        key: DynamicPatternKey,
        scope: DynamicPatternScope,
        left: ScalarCell,
    ) -> Option<ScalarCell>;
    /// Render the signed cell domain exactly as the native executor does.
    fn spelling(&self, value: ScalarCell) -> WordSpelling<'_>;
    /// Compare two present words using their signed, textual or positional domains.
    fn order_cells(&mut self, left: ScalarCell, right: ScalarCell) -> Option<Ordering>;
    /// Borrow a resolved symbol in this worker's dictionary.
    fn symbol(&self, id: TextId) -> TextBytes<'_>;
    /// Produce one spelling and retain it in the same worker's dictionary.
    ///
    /// # Errors
    /// Returns the original binding or evaluation error for invalid operands.
    fn make_text(
        &mut self,
        selected: Function,
        values: &[ScalarCell],
    ) -> Result<ScalarCell, OperatorFault>;
}
