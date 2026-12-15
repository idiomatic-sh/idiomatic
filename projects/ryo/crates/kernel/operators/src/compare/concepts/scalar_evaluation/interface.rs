//! Evaluate scalar cells against the selected worker's actual symbols and paths.
use crate::compare::schema::{DynamicPatternScope, DynamicPatternSlot, ScalarCell, WordSpelling};
use crate::compare::types::{AnswerScope, BoundComparison, Comparator, Function, Scalar};
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::column_read::interface::ColumnReadServicePort as ColumnRead;
use ryo_table::table::types::{CellKind, CellWord, RowNumber};

/// Resolve, order and test values without passing the dictionary between operations.
pub(crate) trait ScalarEvaluationServicePort:
    crate::scalar_match::interface::ScalarMatchServicePort
{
    /// Resolve a row against the worker's current columns and answer cache.
    fn evaluate_row<Col>(
        &mut self,
        term: &Scalar,
        columns: &[Vec<Col>],
        rows: &[RowNumber],
        answers: &mut crate::compare::types::AnswerBank,
    ) -> Result<ScalarCell, OperatorFault>
    where
        Col: ColumnRead;
    /// Probe the pattern cache or compile the requested dynamic spelling on a miss.
    fn evaluate_dynamic_pattern(
        &mut self,
        function: Function,
        left: ScalarCell,
        right: ScalarCell,
        answers: &mut crate::compare::types::AnswerBank,
    ) -> Result<ScalarCell, OperatorFault>;
    /// Evaluate a file-constant term independently of row state.
    fn evaluate_file(&mut self, term: &Scalar, file: CellWord)
    -> Result<ScalarCell, OperatorFault>;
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
    /// Render the signed cell domain exactly as the native executor does.
    fn spelling(&self, value: ScalarCell) -> WordSpelling<'_>;
    /// Compare two present words using their signed, textual or positional domains.
    fn order_cells(&mut self, left: ScalarCell, right: ScalarCell) -> Option<std::cmp::Ordering>;
    /// Borrow a resolved symbol in this worker's dictionary.
    fn symbol(
        &self,
        id: ryo_symbols::lookup::types::TextId,
    ) -> ryo_symbols::lookup::types::TextBytes<'_>;
    /// Produce one spelling and retain it in the same worker's dictionary.
    fn make_text(
        &mut self,
        selected: Function,
        values: &[ScalarCell],
    ) -> Result<ScalarCell, OperatorFault>;
    /// Find the first conjunct that rejects this file without reading rows.
    fn file_rejection<'a>(
        &mut self,
        predicate: &'a Scalar,
        file: CellWord,
        file_domain: crate::operands::types::FileDomain,
    ) -> Option<&'a Scalar>;
}
