//! Literal predicate binding for plans that examine many words.
use crate::compare::types::{BoundComparison, Function, LiteralText};
use crate::operator_catalog::errors::OperatorFault;
use ryo_symbols::TextBytes;
/// Compile the constant operand once for repeated tests.
pub trait Compare {
    /// Bind one literal as the right operand, refusing text makers.
    ///
    /// A caller selects a scalar function. Equality and ordering are typed expression operations.
    ///
    /// ```
    /// use instrumentation::Off;
    /// use ryo_operators::{Compare, CompareService, Function};
    /// let compare = CompareService::new(ryo_operators::FunctionItems::all(), Off);
    /// assert!(compare.bind(Function::GlobAny, b"a*".as_slice().into()).is_ok());
    /// ```
    ///
    /// ```compile_fail,E0308
    /// use instrumentation::Off;
    /// use ryo_operators::{Comparator, Compare, CompareService};
    /// let compare = CompareService::new(ryo_operators::FunctionItems::all(), Off);
    /// let _ = compare.bind(Comparator::Equal, b"a".as_slice().into());
    /// ```
    ///
    /// ```compile_fail,E0308
    /// use instrumentation::Off;
    /// use ryo_operators::{Comparator, Compare, CompareService};
    /// let compare = CompareService::new(ryo_operators::FunctionItems::all(), Off);
    /// let _ = compare.bind(Comparator::Less, b"a".as_slice().into());
    /// ```
    ///
    /// Functions select their own implementation. There is no public receiver that can run
    /// another family's operation through the prefix matcher.
    ///
    /// ```compile_fail,E0603
    /// use ryo_operators::compare::collections::functions::starts_with::item::StartsWithItem;
    /// ```
    ///
    /// # Errors
    /// Returns the regex compiler's reason or the wrong-function fault.
    fn bind(
        &self,
        function: Function,
        right: TextBytes<'_>,
    ) -> Result<BoundComparison, OperatorFault>;
    /// Compile all the alternative globs from the query.
    ///
    /// # Errors
    /// Returns a binding fault if the comparison cannot be prepared.
    fn bind_globs(&self, patterns: &[LiteralText]) -> Result<BoundComparison, OperatorFault>;
}

use super::collections::functions::interface::{FunctionInput, FunctionResult, PredicateInput};

/// Select an implementation for each authored function. Clones must preserve the
/// same mapping in preparation, stopping and row evaluation. The selected function
/// must support the requested result kind and any glob alternatives.
pub trait ScalarSelectionServicePort {
    /// Return the implementation identity used for both execution and observation.
    fn select(&self, function: Function) -> Function;
}

/// A prepared right operand can test a subject without binding again.
pub(crate) trait BoundPredicateServicePort {
    /// Test the left operand against this prepared value.
    fn test(&self, text: TextBytes<'_>) -> crate::compare::types::PredicateOutcome;
}

/// Natural ordering shared by predicate evaluation and sorting.
pub(crate) trait NaturalOrderServicePort {
    /// Compare runs of digits and non-whitespace Unicode characters.
    fn natural_cmp(&self, right: crate::compare::types::ScalarText<'_>) -> std::cmp::Ordering;
}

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
    fn prepare(
        &self,
        selected: Function,
        input: PredicateInput<'_>,
    ) -> Result<BoundComparison, OperatorFault>;
    /// Render operands using the selected text maker.
    fn write(
        &self,
        selected: Function,
        values: &[TextBytes<'_>],
        scratch: &mut super::types::MadeText,
    ) -> Result<(), OperatorFault>;
}
