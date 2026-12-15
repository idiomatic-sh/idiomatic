//! Typed dispatch over the selected scalar function collection.
use crate::compare::collections::functions::interface::{
    FunctionInput, FunctionResult, PredicateInput,
};
use crate::compare::concepts::glob_compiler::interface::GlobCompilerServicePort;
use crate::compare::types::{BoundComparison, Function, MadeText};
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
    ) -> Result<FunctionResult, OperatorFault>
    where
        Self: GlobCompilerServicePort;
    /// Select and bind one literal predicate.
    fn bind_literal(
        &self,
        function: Function,
        bytes: TextBytes<'_>,
    ) -> Result<BoundComparison, OperatorFault>
    where
        Self: GlobCompilerServicePort;
    /// Compile an operand for the selected predicate.
    fn prepare_predicate(
        &self,
        selected: Function,
        input: PredicateInput<'_>,
    ) -> Result<BoundComparison, OperatorFault>
    where
        Self: GlobCompilerServicePort;
    /// Render operands using the selected text maker.
    fn write(
        &self,
        selected: Function,
        values: &[TextBytes<'_>],
    ) -> Result<MadeText, OperatorFault>;
}
