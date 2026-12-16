//! Bind independently selected base, literal and union writers.
use super::interface::{BaseOutput, RowsOutput, UnionOutput};
use super::interface::{OutputBindingServicePort, OutputPolicies};
use super::service::OutputBindingService;
use crate::observation::interface::ObservationServicePort;
use instrumentation::Instruments;

/// Reuse the caller's recorder for each borrowed output.
pub fn new<I, B, R, U>(
    instruments: I,
    base: B,
    rows: R,
    union: U,
) -> impl OutputBindingServicePort<
    OutputPolicy = OutputPolicies<I, B, R, U>,
    Base = B,
    Rows = R,
    Union = U,
> + ObservationServicePort<Kit = I>
+ Clone
+ Send
+ Sync
where
    I: Instruments,
    B: BaseOutput<OutputPolicies<I, B, R, U>> + Clone + Send + Sync,
    R: RowsOutput<OutputPolicies<I, B, R, U>> + Clone + Send + Sync,
    U: UnionOutput<OutputPolicies<I, B, R, U>> + Clone + Send + Sync,
{
    OutputBindingService::new(instruments, base, rows, union)
}
