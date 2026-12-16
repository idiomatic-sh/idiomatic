//! Bind the current output to the observation policy selected by this worker.
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;

/// A physical operation borrows its selected worker and IO together.
pub(crate) trait OutputBindingServicePort {
    /// Policy retained across outputs, including grouping where applicable.
    type Policy: ObservationServicePort;
    /// Borrow the selected policy before lending the destination.
    fn output_policy(&self) -> &Self::Policy;
    /// Keep the worker's policy and all IO loans together until completion.
    type Output<'a, Io>: From<(&'a Self::Policy, Io)>
    where
        Self: 'a;
}

/// Borrow the worker's policy for the duration of a physical write.
pub(crate) struct ObservedWriter<'a, Worker, Io>(
    /// Worker whose observation and grouping policies were selected at composition.
    pub(crate) &'a Worker,
    /// Operation-specific inputs and exclusive destination.
    pub(crate) Io,
);

impl<Worker: ObservationServicePort> OutputBindingServicePort for Worker {
    type Policy = Self;
    fn output_policy(&self) -> &Self {
        self
    }
    type Output<'a, Io>
        = ObservedWriter<'a, Self, Io>
    where
        Self: 'a;
}

impl<'a, Worker: ObservationServicePort, Io> From<(&'a Worker, Io)>
    for ObservedWriter<'a, Worker, Io>
{
    fn from((worker, io): (&'a Worker, Io)) -> Self {
        Self(worker, io)
    }
}
