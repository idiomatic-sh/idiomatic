//! Contract for a repeatable production operation.
use super::{capture::Capture, error::ReplayError, operation::OperationId};
use crate::report::checks::OracleChecks;
use instrumentation::Instruments;

/// Restored input state and the answer independently recorded by the reference.
#[derive(Clone, Copy, Debug)]
pub struct Preparation<State, Oracle> {
    /// Fresh state supplied to the measured production operation.
    pub prepared: State,
    /// Independent oracle consumed after the measured interval.
    pub expected: Oracle,
}

/// One repeatable production workload with a separately checked answer.
///
/// `Input` is the state supplied by the composition root before timing. The
/// default passes the recorder directly. A caller can instead bind its concrete
/// services and supply the inferred service type. The binding must use the
/// supplied recorder. The runner checks the declared observations at runtime.
pub trait ReplayCase<I: Instruments, Input = I> {
    /// Name used for selection and comparison.
    const OPERATION: OperationId;
    /// Inputs and mutable state restored before each sample.
    type Prepared;
    /// Independent observations that must agree across fresh preparations.
    /// Keep run-specific verification context in `Prepared` and borrow it through `Output`.
    type Expected: crate::Counterexample<Self> + PartialEq;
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
        kit: Input,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError>;
    /// Execute the production work.
    fn run(state: &mut Self::Prepared) -> Self::Output<'_>;
    /// Record each independent reference expectation outside the collection interval.
    /// Match the names in this capture's `expected_outputs` exactly. Compare the returned
    /// values or effects against an independent reference, including order and faults.
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a;
}
