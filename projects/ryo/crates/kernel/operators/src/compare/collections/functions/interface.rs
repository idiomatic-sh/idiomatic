//! The executable contract for a scalar function selected by the query.
use crate::compare::types::{BoundComparison, Function};
use crate::operator_catalog::errors::OperatorFault;
use crate::run::types::OperatorsPoint;

/// A function that writes the spelling produced by a query call.
pub(crate) type WriteText<Owner> = fn(
    &Owner,
    &[ryo_symbols::TextBytes<'_>],
    &mut crate::compare::types::MadeText,
) -> Result<(), OperatorFault>;

/// Borrowed argument of the selected predicate binder.
pub(crate) enum PredicateInput<'a> {
    /// A single scalar spelling, including a single glob.
    Single(ryo_symbols::TextBytes<'a>),
    /// Alternatives supplied together by a glob-list expression.
    Alternatives(&'a [crate::compare::types::LiteralText]),
}

/// The typed capability supplied by a predicate or a text-making function.
#[derive(Clone, Copy, Debug)]
pub(crate) enum FunctionOperation<Owner> {
    /// Compile the right operand once before testing subjects.
    Predicate(fn(&Owner, PredicateInput<'_>) -> Result<BoundComparison, OperatorFault>),
    /// Write the evaluated arguments to the worker's scratch buffer.
    MakeText(WriteText<Owner>),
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

/// Each query function supplies its own registration and implementation.
pub(crate) trait FunctionsItem {
    /// Typed identifier supplied by the lowered query.
    const NAME: Function;
    /// Additional calling convention beyond the static predicate or text result kind.
    const MODE: PredicateMode = PredicateMode::Direct;
    /// Whether a call produces a flag or text, available without constructing a service.
    const KIND: FunctionKind;
    /// Instantiate the operation for the root's selected instrumentation type.
    fn operation<Owner>(&self) -> FunctionOperation<Owner>
    where
        Owner: crate::operator_catalog::concepts::observation::interface::OperationInstruments;
    /// Point recorded when the caller binds this function.
    const POINT: OperatorsPoint;
}

/// Scalar capabilities used during static plan preparation.
#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) enum FunctionKind {
    /// Binds a right operand before testing subjects.
    Predicate,
    /// Writes a derived spelling.
    MakeText,
}

/// Declare the actual production operation and its static capability together at the item.
macro_rules! scalar_operation {
    (Predicate(|$right:ident| $work:block)) => {
        scalar_operation!(Predicate(|functions, $right| $work));
    };
    (Predicate(|$owner:ident, $right:ident| $work:block)) => {
        scalar_operation!(Patterns(|$owner, input| {
            let super::super::interface::PredicateInput::Single($right) = input else {
                return Err(crate::operator_catalog::errors::OperatorFault::WrongBinding);
            };
            $work
        }));
    };
    (Patterns(|$owner:ident, $right:ident| $work:block)) => {
        const KIND: super::super::interface::FunctionKind =
            super::super::interface::FunctionKind::Predicate;
        fn operation<Owner>(&self) -> super::super::interface::FunctionOperation<Owner>
        where
            Owner: crate::operator_catalog::concepts::observation::interface::OperationInstruments,
        {
            super::super::interface::FunctionOperation::Predicate(|$owner, $right| {
                instrumentation::Instruments::measure($owner.operation_observer(),
                    concat!(module_path!(), stringify!(::), stringify!(bind)).into(),
                    || $work,
                )
            })
        }
    };
    (MakeText(|$operands:ident, $scratch:ident| $work:block)) => {
        const KIND: super::super::interface::FunctionKind =
            super::super::interface::FunctionKind::MakeText;
        fn operation<Owner>(&self) -> super::super::interface::FunctionOperation<Owner>
        where
            Owner: crate::operator_catalog::concepts::observation::interface::OperationInstruments,
        {
            super::super::interface::FunctionOperation::MakeText(
                |functions, $operands, $scratch| {
                    instrumentation::Instruments::measure(functions.operation_observer(),
                        concat!(module_path!(), stringify!(::), stringify!(write)).into(),
                        || $work,
                    )
                },
            )
        }
    };
}

/// One entry in the closed scalar vocabulary.
#[derive(Debug)]
pub struct ScalarFunction<Owner> {
    /// Function identifier passed to an injected binder.
    pub(crate) name: Function,
    /// The capability supplied by the function's owner.
    pub(crate) operation: FunctionOperation<Owner>,
    /// Identifies this function in binding observations.
    pub(crate) point: OperatorsPoint,
}

/// A deterministic remapping of the closed scalar vocabulary.
///
/// Outside implementations can select existing operations through [`crate::FunctionItems`].
/// The callback representation stays private. The composition root supplies clones of one
/// configured selection to the binder and stop policy. The kernels inherit the binder’s mapping. Cloning must preserve its
/// mapping for the worker lifetime, including any shared dependencies. Query spelling,
/// identity and result kind are fixed by the protocol. Instrumentation names the implementation
/// that actually ran, even when its name differs from the query spelling. A glob list
/// requires a callback that accepts several alternatives. A single pattern can also
/// use that callback.
pub trait ScalarSelection<Owner> {
    /// Borrow the selected item to obtain its registered operation.
    fn select(&self, function: Function) -> ScalarFunction<Owner>;
}

/// Matches the scalar selection type across the binder, evaluator and stop policy.
/// This type check cannot establish that two instances share a configuration. The
/// composition root is responsible for supplying clones of one configured selection.
///
/// ```compile_fail,E0271
/// use instrumentation::Off;
/// use ryo_operators::{FunctionItems, KernelPrepare, RunService, ScalarFamily, StopsService};
/// struct OtherSelection;
/// fn mismatched<K: KernelPrepare + ScalarFamily<Selection = OtherSelection>>(kernels: K) {
///     let stops = StopsService::new(FunctionItems::all(), Off);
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
pub(crate) trait KernelBinding {
    /// Bind a single predicate's right operand.
    fn bind(
        &self,
        function: Function,
        right: ryo_symbols::TextBytes<'_>,
    ) -> Result<BoundComparison, OperatorFault>;
    /// Bind all alternatives of a glob list.
    fn bind_globs(
        &self,
        patterns: &[crate::compare::types::LiteralText],
    ) -> Result<BoundComparison, OperatorFault>;
}
