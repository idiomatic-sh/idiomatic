//! Bind the physical output operations to the recorder selected for this worker.
use super::interface::OutputBindingServicePort;
use super::interface::{BaseOutput, RowsOutput, UnionOutput};
use crate::observation::interface::ObservationServicePort;
use instrumentation::Instruments;
use std::marker::PhantomData;

/// Output operations selected once at the composition root.
#[derive(Clone)]
pub(super) struct OutputBindingService<I, B, R, U> {
    /// Shared by the table, literal and union writers.
    instruments: I,
    /// Base publication policy.
    base: PhantomData<B>,
    /// Literal emission policy.
    rows: PhantomData<R>,
    /// Set union policy.
    union: PhantomData<U>,
}

impl<I: Instruments, B, R, U> OutputBindingService<I, B, R, U> {
    /// Retain the caller's observer without constructing another recorder.
    pub(super) const fn new(instruments: I) -> Self {
        Self {
            instruments,
            base: PhantomData,
            rows: PhantomData,
            union: PhantomData,
        }
    }
}

impl<I: Instruments, B, R, U> ObservationServicePort for OutputBindingService<I, B, R, U> {
    type Kit = I;
    fn operation_observer(&self) -> &I {
        &self.instruments
    }
}

impl<I: Instruments, B, R, U> OutputBindingServicePort for OutputBindingService<I, B, R, U>
where
    B: BaseOutput<I>,
    R: RowsOutput<I>,
    U: UnionOutput<I>,
{
    type OutputPolicy = I;
    fn output_policy(&self) -> &I {
        self.instruments.measure_leaf(
            concat!(module_path!(), stringify!(::output_policy)).into(),
            || &self.instruments,
        )
    }
    type Base = B;
    type Rows = R;
    type Union = U;
}
