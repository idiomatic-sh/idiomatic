//! Literal predicate binding for plans that examine many words.
use crate::compare::types::{BoundComparison, Function, LiteralText, PredicateOutcome};
use crate::operator_catalog::errors::OperatorFault;
use ryo_symbols::lookup::types::TextBytes;
/// Compile the constant operand once for repeated tests.
pub trait CompareServicePort {
    /// Bind one literal as the right operand, refusing text makers.
    ///
    /// A caller selects a scalar function. Equality and ordering are typed expression operations.
    ///
    /// ```
    /// use instrumentation::Off;
    /// use ryo_operators::{compare::interface::CompareServicePort, compare::types::Function};
    /// use ryo_operators::compare::concepts::{evaluation_binding, glob_matching, glob_pattern, scalar_evaluation};
    /// let compiler = glob_matching::factory::new(Off, glob_pattern::factory::new(Off));
    /// let items = ryo_operators::scalar_selection::factory::new(Off);
    /// let scalar = scalar_evaluation::factory::new(Off, items);
    /// let evaluation = evaluation_binding::factory::new(scalar, compiler, Off);
    /// let compare = ryo_operators::compare::factory::new(evaluation, Off);
    /// assert!(compare.bind(Function::GlobAny, b"a*".as_slice().into()).is_ok());
    /// ```
    ///
    /// ```compile_fail,E0308
    /// use instrumentation::Off;
    /// use ryo_operators::{compare::types::Comparator, compare::interface::CompareServicePort};
    /// use ryo_operators::compare::concepts::{evaluation_binding, glob_matching, glob_pattern, scalar_evaluation};
    /// let compiler = glob_matching::factory::new(Off, glob_pattern::factory::new(Off));
    /// let items = ryo_operators::scalar_selection::factory::new(Off);
    /// let scalar = scalar_evaluation::factory::new(Off, items);
    /// let evaluation = evaluation_binding::factory::new(scalar, compiler, Off);
    /// let compare = ryo_operators::compare::factory::new(evaluation, Off);
    /// let _ = compare.bind(Comparator::Equal, b"a".as_slice().into());
    /// ```
    ///
    /// ```compile_fail,E0308
    /// use instrumentation::Off;
    /// use ryo_operators::{compare::types::Comparator, compare::interface::CompareServicePort};
    /// use ryo_operators::compare::concepts::{evaluation_binding, glob_matching, glob_pattern, scalar_evaluation};
    /// let compiler = glob_matching::factory::new(Off, glob_pattern::factory::new(Off));
    /// let items = ryo_operators::scalar_selection::factory::new(Off);
    /// let scalar = scalar_evaluation::factory::new(Off, items);
    /// let evaluation = evaluation_binding::factory::new(scalar, compiler, Off);
    /// let compare = ryo_operators::compare::factory::new(evaluation, Off);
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
    /// Evaluate a compiled comparison without binding the pattern again.
    #[must_use = "the verdict determines whether the row is retained"]
    fn holds(&self, comparison: &BoundComparison, text: TextBytes<'_>) -> PredicateOutcome;
}
