//! The executable contract for a scalar function selected by the query.
use crate::compare::types::{BoundComparison, Function, LiteralText, MadeText};
use crate::operator_catalog::errors::OperatorFault;
use ryo_symbols::lookup::types::TextBytes;

/// Borrowed argument of the selected predicate binder.
#[derive(Debug)]
pub enum PredicateInput<'a> {
    /// A single scalar spelling, including a single glob.
    Single(TextBytes<'a>),
    /// Alternatives supplied together by a glob-list expression.
    Alternatives(&'a [LiteralText]),
}

/// Operands of a scalar call after resolving the query's names.
#[derive(Debug)]
pub enum FunctionInput<'a> {
    /// Prepare the right side of a comparison.
    Bind(PredicateInput<'a>),
    /// Render the complete operand sequence into reusable storage.
    Write(&'a [TextBytes<'a>], &'a mut MadeText),
}

/// Effect of the requested scalar operation.
#[derive(Debug)]
pub enum FunctionResult {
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
pub trait FunctionsItem {
    /// Identify the query function before dispatch to this item.
    const NAME: Function;
    /// Evaluate with the observer chosen at construction.
    ///
    /// # Errors
    /// Rejects incompatible operands and invalid predicate patterns.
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
/// use ryo_operators::kernels::interface::KernelsServicePort;
/// use ryo_operators::{compare::types::FunctionItems, compare::collections::functions::interface::ScalarFamily};
/// use ryo_table::worker_tables::interface::WorkerTablesServicePort;
/// struct OtherSelection;
/// fn mismatched<Store: WorkerTablesServicePort, K: KernelsServicePort<Store> + ScalarFamily<Selection = OtherSelection>>(kernels: K,prefix:impl ryo_operators::prefix::interface::PrefixServicePort) {
///     let stops = ryo_operators::stops::factory::new::<Store, _, _, _>(FunctionItems,prefix, Off);
///     let _ = ryo_operators::run::concepts::run_driver::factory::new::<Store,_,_,_,_>(
///         kernels, stops, ryo_operators::run::concepts::evaluate::factory::new(Off), Off,
///     );
/// }
/// ```
pub trait ScalarFamily {
    /// The selection type determined by the composition root.
    type Selection;
}
