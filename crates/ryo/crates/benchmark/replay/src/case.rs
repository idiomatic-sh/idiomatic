//! Contract for a repeatable production operation.
use super::{capture::Capture, error::ReplayError, operation::OperationId};
use ryo_measure::Instruments;

/// One repeatable production workload with a separately checked answer.
pub trait ReplayCase<I: Instruments> {
    /// Name used for selection and comparison.
    const OPERATION: OperationId;
    /// Inputs and mutable state restored before each sample.
    type Prepared;
    /// Independent observations from the reference.
    type Expected;
    /// Completed output, possibly borrowed from prepared state.
    type Output<'a>
    where
        Self::Prepared: 'a;

    /// Restore inputs and pre-operation state.
    ///
    /// # Errors
    ///
    /// Reports an unreadable capture or incompatible starting state.
    fn prepare(capture: &Capture, kit: I) -> Result<(Self::Prepared, Self::Expected), ReplayError>;
    /// Execute the production work.
    fn run(state: &mut Self::Prepared) -> Self::Output<'_>;
    /// Verify outside the collection interval.
    ///
    /// # Errors
    ///
    /// Reports a result that differs from the independently recorded expectation.
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>) -> Result<(), ReplayError>
    where
        Self::Prepared: 'a;
}
