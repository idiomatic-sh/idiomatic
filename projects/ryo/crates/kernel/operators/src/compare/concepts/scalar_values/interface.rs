//! Evaluate scalar cells against the selected worker's actual symbols and paths.
use crate::compare::schema::{
    CachedPatternEvaluation, CellOrder, DynamicPatternScope, PatternSlotLookup, ScalarCell,
    WordSpelling,
};
use crate::compare::types::{
    AnswerBank, AnswerScope, BoundComparison, Comparator, DynamicPatternKey, Function, Membership,
    SymbolSet,
};
use crate::kernels::concepts::flat_eval::schema::ComparisonInputs;
use crate::operator_catalog::errors::OperatorFault;
use crate::scalar_match::interface::ScalarMatchServicePort;
use ryo_symbols::lookup::types::{TextBytes, TextId};
use ryo_table::table::types::CellKind;

/// Native single-cell operations used by the row and file evaluator.
pub(crate) trait ScalarValuesServicePort: ScalarMatchServicePort {
    /// Apply a selected function directly to evaluated operands.
    ///
    /// # Errors
    /// Returns the first binding, arity or text construction fault.
    fn invoke(
        &mut self,
        function: Function,
        selected: Function,
        values: &[ScalarCell],
    ) -> Result<ScalarCell, OperatorFault>;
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
        inputs: ComparisonInputs,
        left_value: ScalarCell,
        right_value: ScalarCell,
    ) -> ScalarCell;
    /// Evaluate `Scalar::MemberSet` using the O(1)/O(log B) bitset on matching kinds and exact comparisons otherwise.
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
        bank: &mut AnswerBank,
    ) -> ScalarCell;
    /// Resolve the dynamic-pattern cache slot for `right` when it carries a `TextId`, syncing `answers`.
    fn lookup_dynamic_pattern_slot(
        &mut self,
        function: Function,
        right: ScalarCell,
        answers: &mut AnswerBank,
    ) -> PatternSlotLookup;
    /// Evaluate `left` against a dynamic pattern already stored in `answers`, updating the last-file memo.
    fn eval_cached_dynamic_pattern(
        &mut self,
        answers: &mut AnswerBank,
        key: DynamicPatternKey,
        scope: DynamicPatternScope,
        left: ScalarCell,
    ) -> CachedPatternEvaluation;
    /// Render the signed cell domain exactly as the native executor does.
    fn spelling(&self, value: ScalarCell) -> WordSpelling<'_>;
    /// Compare two present words using their signed, textual or positional domains.
    fn order_cells(&mut self, left: ScalarCell, right: ScalarCell) -> CellOrder;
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
