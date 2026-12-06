//! Typed replay protocol for production Ryo operations.
use ryo_measure::Instruments;
use ryo_replay_core::{Capture, OperationId, Preparation, ReplayError};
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
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError>;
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

/// Forwards the checked production contract to the instrument-independent collector.
pub(crate) struct BoundCase<C>(std::marker::PhantomData<C>);

impl<C, I> ryo_replay_core::ReplayCase<I> for BoundCase<C>
where
    C: ReplayCase<I>,
    I: Instruments,
{
    const OPERATION: OperationId = C::OPERATION;
    type Prepared = C::Prepared;
    type Expected = C::Expected;
    type Output<'a>
        = C::Output<'a>
    where
        C::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        C::prepare(capture, kit)
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        C::run(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>) -> Result<(), ReplayError>
    where
        Self::Prepared: 'a,
    {
        C::verify(expected, actual)
    }
}
