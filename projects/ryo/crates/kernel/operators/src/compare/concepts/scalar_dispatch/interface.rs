//! Typed dispatch over the selected scalar function collection.
use crate::compare::collections::functions::interface::{
    FunctionInput, FunctionResult, PredicateInput,
};
use crate::compare::types::{BoundComparison, Function};
use crate::operator_catalog::errors::OperatorFault;
use ryo_symbols::lookup::types::TextBytes;
/// Worker operations on the scalar implementation chosen by the caller.
pub(crate) trait ScalarDispatchServicePort {
    /// Check the selection against the authored result kind and calling convention.
    fn scalar_function(&self, function: Function) -> Result<Function, OperatorFault>;
    /// Execute the selected implementation without remapping the name again.
    fn apply(
        &self,
        selected: Function,
        input: FunctionInput<'_>,
    ) -> Result<FunctionResult, OperatorFault>;
    /// Select and bind one literal predicate.
    fn bind_literal(
        &self,
        function: Function,
        bytes: TextBytes<'_>,
    ) -> Result<BoundComparison, OperatorFault>;
    /// Compile an operand for the selected predicate.
    fn prepare_predicate(
        &self,
        selected: Function,
        input: PredicateInput<'_>,
    ) -> Result<BoundComparison, OperatorFault>;
    /// Render operands using the selected text maker.
    fn write(
        &self,
        selected: Function,
        values: &[TextBytes<'_>],
    ) -> Result<crate::compare::types::MadeText, OperatorFault>;
    /// Make a spelling and retain it in the active worker dictionary.
    fn make_text(
        &self,
        selected: Function,
        values: &[crate::compare::schema::ScalarCell],
        res: &mut impl crate::compare::concepts::scalar_words::interface::ScalarWordsServicePort,
    ) -> Result<crate::compare::schema::ScalarCell, OperatorFault>;
}
