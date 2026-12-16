//! Select the native table, literal and union writers.
use super::interface::OutputBindingServicePort;
use super::service::OutputBindingService;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use instrumentation::Instruments;

/// Reuse the caller's recorder for each borrowed output.
pub fn new<I>(
    instruments: I,
) -> impl OutputBindingServicePort<OutputPolicy = I>
+ ObservationServicePort<Kit = I>
+ Clone
+ Send
+ Sync
where
    I: Instruments,
{
    OutputBindingService::new(instruments)
}
