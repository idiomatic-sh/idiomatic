//! Construct the glob any scalar operation.
use super::super::interface::FunctionsItem;
use super::item::GlobAnyItem;
use crate::compare::concepts::glob_matching::interface::GlobMatchingServicePort;
use crate::observation::interface::ObservationServicePort;

/// Bind a scalar observer and the caller's glob compiler.
///
/// ```
/// use instrumentation::Off;
/// use ryo_operators::compare::{self, concepts::{glob_matching, glob_pattern}};
/// use ryo_operators::compare::collections::functions::{glob_any, interface::{
///     FunctionInput, FunctionResult, FunctionsItem, PredicateInput,
/// }};
/// use ryo_operators::compare::interface::CompareServicePort;
/// use ryo_operators::compare::types::PredicateOutcome;
/// use ryo_operators::scalar_selection;
///
/// let patterns = glob_pattern::factory::new(Off);
/// let compiler = glob_matching::factory::new(Off, patterns);
/// let scalar = compare::concepts::scalar_evaluation::factory::new(Off, scalar_selection::factory::new(Off));
/// let evaluation = compare::concepts::evaluation_binding::factory::new(scalar, compiler.clone(), Off);
/// let worker = compare::factory::new(evaluation, Off);
/// let member = glob_any::factory::new(&worker, &compiler);
/// let choices = ["part*".to_owned().into(), "entry[1-3]".to_owned().into()];
/// let input = FunctionInput::Bind(PredicateInput::Alternatives(&choices));
/// let FunctionResult::Bound(test) = member.apply(input).unwrap() else {
///     panic!("expected a bound predicate");
/// };
/// assert_eq!(worker.holds(&test, b"part".as_slice().into()), PredicateOutcome::Holds);
/// assert_eq!(worker.holds(&test, b"entry2".as_slice().into()), PredicateOutcome::Holds);
/// assert_eq!(worker.holds(&test, b"entry4".as_slice().into()), PredicateOutcome::Fails);
/// ```
pub fn new(
    owner: impl ObservationServicePort,
    compiler: &impl GlobMatchingServicePort,
) -> impl FunctionsItem {
    GlobAnyItem { owner, compiler }
}
