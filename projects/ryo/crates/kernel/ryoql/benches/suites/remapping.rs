//! Original remapping phase observations reached through the public checker.
use super::check::{Input, restore};
use instrumentation::Instruments;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use std::marker::PhantomData;
/// Replay the authenticated hygienic step identities expectation.
pub(crate) struct RemappingReplay<I>(PhantomData<I>);
impl<I: Instruments> ReplayCase<I> for RemappingReplay<I> {
    const OPERATION: OperationId = OperationId::new("ryoql.remapping");
    type Prepared = Input<I>;
    type Expected = Vec<String>;
    type Output<'a> = Vec<Result<ryo_ryoql::CheckedQuery, ryo_ryoql::CheckError>>;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        restore(capture, kit, "remapping")
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        super::check::checked(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        super::check::compare(
            expected,
            actual,
            checks,
            "hygienic-step-identities",
            |query, rows| {
                let id = &query.source;
                for step in &query.linked.steps {
                    if let ryo_ryoql::StepIdentified::Assigned(identity) = step.name.1 {
                        rows.push(format!(
                            "remapping\t{id}\t{}\t{}",
                            step.name.0,
                            u64::from(identity)
                        ));
                    }
                }
            },
        );
    }
}

/// Exercise a single remapped select, checking the source and its substituted filter value.
pub(crate) struct RemapReplay;
impl ReplayCase<ryo_replay::RecordingKit> for RemapReplay {
    const OPERATION: OperationId = OperationId::new("ryoql.select-remap");
    type Prepared = Input<ryo_replay::ComponentKit>;
    type Expected = Vec<String>;
    type Output<'a> = Vec<Result<ryo_ryoql::CheckedQuery, ryo_ryoql::CheckError>>;
    fn prepare(
        capture: &Capture,
        kit: ryo_replay::RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        super::check::invocation(
            capture,
            kit.at_point("ryo_ryoql::remapping::service::remap_select"),
            "bound-call",
        )
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        super::check::checked(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        super::binding::ArgumentsReplay::verify(expected, actual, checks);
    }
}
