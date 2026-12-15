//! The executable contract for a scalar function selected by the query.
use crate::compare::types::{BoundComparison, Function};
use crate::operator_catalog::errors::OperatorFault;

/// Borrowed argument of the selected predicate binder.
pub(crate) enum PredicateInput<'a> {
    /// A single scalar spelling, including a single glob.
    Single(ryo_symbols::lookup::types::TextBytes<'a>),
    /// Alternatives supplied together by a glob-list expression.
    Alternatives(&'a [crate::compare::types::LiteralText]),
}

/// Operands of a scalar call after resolving the query's names.
pub(crate) enum FunctionInput<'a> {
    /// Prepare the right side of a comparison.
    Bind(PredicateInput<'a>),
    /// Render the complete operand sequence into reusable storage.
    Write(
        &'a [ryo_symbols::lookup::types::TextBytes<'a>],
        &'a mut crate::compare::types::MadeText,
    ),
}

/// Effect of the requested scalar operation.
#[derive(Debug)]
pub(crate) enum FunctionResult {
    /// Prepared comparison for subsequent rows.
    Bound(BoundComparison),
    /// The requested bytes are now in the supplied buffer.
    Written,
}

/// The input and caching rules of the implementation selected for a predicate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PredicateMode {
    /// Ordinary binary comparison or a non-predicate.
    Direct,
    /// Reject a non-text right operand before binding.
    TextOnly,
    /// Cache a pattern for each dynamic right-hand text.
    Pattern,
    /// Accept several glob alternatives and cache dynamic patterns.
    Patterns,
}

/// Each query function implements the same call contract.
pub(crate) trait FunctionsItem {
    /// Fixed query vocabulary identity used to verify the dispatch table.
    const NAME: Function;
    /// Validate a selected name before entering this item.
    fn name(&self) -> Function {
        Self::NAME
    }
    /// Evaluate with the observer chosen at construction.
    fn apply(&self, input: FunctionInput<'_>) -> Result<FunctionResult, OperatorFault>;
}

/// Scalar capabilities used during static plan preparation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum FunctionKind {
    /// Binds a right operand before testing subjects.
    Predicate,
    /// Writes a derived spelling.
    MakeText,
}

/// Matches the scalar selection type across the binder, evaluator and stop policy.
/// This type check cannot establish that two instances share a configuration. The
/// composition root is responsible for supplying clones of one configured selection.
///
/// ```compile_fail,E0271
/// use instrumentation::Off;
/// use ryo_operators::{FunctionItems, KernelPrepare, RunService, ScalarFamily, StopsService};
/// struct OtherSelection;
/// fn mismatched<K: KernelPrepare + ScalarFamily<Selection = OtherSelection>>(kernels: K,prefix:impl ryo_operators::prefix::interface::PrefixServicePort) {
///     let stops = StopsService::new(FunctionItems::all(),prefix, Off);
///     let _ = RunService::new(kernels, stops, Off);
/// }
/// ```
pub trait ScalarFamily {
    /// The selection type determined by the composition root.
    type Selection;
}

/// A comparison binder supplies its configured scalar mapping to the row evaluator.
pub trait ScalarBindings: ScalarFamily {
    /// Borrow the policy used when binding predicates.
    fn selected_functions(&self) -> &Self::Selection;
}

/// Compile predicates during kernel preparation without exposing a public comparator.
pub(crate) trait KernelBindingServicePort {
    /// Bind a single predicate's right operand.
    fn bind(
        &self,
        function: Function,
        right: ryo_symbols::lookup::types::TextBytes<'_>,
    ) -> Result<BoundComparison, OperatorFault>;
    /// Bind all alternatives of a glob list.
    fn bind_globs(
        &self,
        patterns: &[crate::compare::types::LiteralText],
    ) -> Result<BoundComparison, OperatorFault>;
}
