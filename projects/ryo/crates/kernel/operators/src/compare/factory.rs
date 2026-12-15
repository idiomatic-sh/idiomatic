//! Bind caller-selected scalar functions and instrumentation to a comparison worker.
use super::concepts::scalar_bindings::interface::ScalarBindingsServicePort;
use super::concepts::scalar_selection::interface::ScalarSelectionServicePort;
use super::interface::CompareServicePort;
use super::service::CompareService;
use crate::match_binding::interface::MatchBindingServicePort;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use instrumentation::Instruments;

/// Use the same function selection for literal binding, row evaluation and file matching.
pub fn new<I, Fns>(
    items: Fns,
    instruments: I,
) -> impl CompareServicePort
+ ScalarBindingsServicePort<Selection = Fns>
+ MatchBindingServicePort
+ ObservationServicePort<Kit = I>
+ Clone
where
    I: Instruments,
    Fns: ScalarSelectionServicePort + Clone,
{
    CompareService::new(items, instruments)
}
