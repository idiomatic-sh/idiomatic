//! Bind the physical output operations to the recorder selected for this worker.
use super::interface::{
    BaseOutputServicePort, OutputBindingServicePort, OutputPolicies, RowsOutputServicePort,
    UnionOutputServicePort,
};
use crate::observation::interface::ObservationServicePort;
use instrumentation::Instruments;

/// Output operations selected once at the composition root.
#[derive(Clone)]
pub(super) struct OutputBindingService<I, B, R, U> {
    /// The selected families and their shared observer.
    policies: OutputPolicies<I, B, R, U>,
}

impl<I: Instruments, B, R, U> OutputBindingService<I, B, R, U> {
    /// Retain the caller's observer without constructing another recorder.
    pub(super) const fn new(instruments: I, base: B, rows: R, union: U) -> Self {
        Self {
            policies: OutputPolicies {
                observer: instruments,
                base,
                rows,
                union,
            },
        }
    }
}

impl<I, B, R, U> AsRef<I> for OutputPolicies<I, B, R, U> {
    fn as_ref(&self) -> &I {
        &self.observer
    }
}

impl<I: Instruments, B, R, U> ObservationServicePort for OutputBindingService<I, B, R, U> {
    type Kit = I;
    fn operation_observer(&self) -> &I {
        &self.policies.observer
    }
}

impl<I: Instruments, B, R, U> OutputBindingServicePort for OutputBindingService<I, B, R, U>
where
    B: BaseOutputServicePort<OutputPolicies<I, B, R, U>>,
    R: RowsOutputServicePort<OutputPolicies<I, B, R, U>>,
    U: UnionOutputServicePort<OutputPolicies<I, B, R, U>>,
{
    type OutputPolicy = OutputPolicies<I, B, R, U>;
    fn output_policy(&self) -> &Self::OutputPolicy {
        self.policies.observer.measure_leaf(
            concat!(module_path!(), stringify!(::output_policy)).into(),
            || &self.policies,
        )
    }
    type Base = B;
    type Rows = R;
    type Union = U;
}
