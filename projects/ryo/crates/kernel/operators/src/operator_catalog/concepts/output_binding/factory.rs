//! Bind independently selected base, literal and union writers.
use super::interface::OutputBindingServicePort;
use super::interface::{BaseOutput, RowsOutput, UnionOutput};
use super::service::OutputBindingService;
use crate::observation::interface::ObservationServicePort;
use instrumentation::Instruments;

/// Reuse the caller's recorder for each borrowed output.
pub fn new<I, B, R, U>(
    instruments: I,
) -> impl OutputBindingServicePort<OutputPolicy = I>
+ ObservationServicePort<Kit = I>
+ Clone
+ Send
+ Sync
where
    I: Instruments,
    B: BaseOutput<I> + Clone + Send + Sync,
    R: RowsOutput<I> + Clone + Send + Sync,
    U: UnionOutput<I> + Clone + Send + Sync,
{
    OutputBindingService::<I, B, R, U>::new(instruments)
}
