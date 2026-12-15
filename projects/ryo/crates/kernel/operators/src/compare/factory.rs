//! Bind caller-selected scalar functions and instrumentation to a comparison worker.
use super::concepts::scalar_bindings::interface::ScalarBindingsServicePort;
use super::concepts::scalar_selection::interface::ScalarSelectionServicePort;
use super::interface::CompareServicePort;
use super::service::CompareService;
use crate::compare::concepts::glob_compiler::interface::GlobCompilerServicePort;
use crate::compare::concepts::glob_matching::interface::GlobMatchingServicePort;
use crate::match_binding::interface::MatchBindingServicePort;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use instrumentation::Instruments;

/// Use the supplied scalar selection and glob compiler for literal binding, row evaluation and file matching.
pub fn new<I, Fns>(
    items: Fns,
    globs: impl GlobMatchingServicePort + Clone,
    instruments: I,
) -> impl CompareServicePort
+ ScalarBindingsServicePort<Selection = Fns>
+ GlobCompilerServicePort
+ MatchBindingServicePort
+ ObservationServicePort<Kit = I>
+ Clone
where
    I: Instruments,
    Fns: ScalarSelectionServicePort + Clone,
{
    CompareService::new(items, globs, instruments)
}
