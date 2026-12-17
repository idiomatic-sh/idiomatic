//! Original remapping phase observations reached through the public checker.
use super::binding::ArgumentsReplay;
use super::check;
use super::check::Input;
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError,
};
use ryo_ryoql::check::errors::CheckError;
use ryo_ryoql::check::interface::CheckServicePort;
use ryo_ryoql::check::types::CheckedQuery;
use ryo_ryoql::query_tokens::types::StepIdentified;

/// Replay the authenticated hygienic step identities expectation.
pub(crate) struct RemappingReplay;
impl<I: CheckServicePort + 'static> ReplayCase<RecordingKit, I> for RemappingReplay {
    const OPERATION: OperationId = OperationId::new("ryoql.remapping");
    type Prepared = Input<I>;
    type Expected = Vec<String>;
    type Output<'a> = Vec<Result<CheckedQuery, CheckError>>;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        check::restore(capture, kit, "remapping")
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        check::checked(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        check::compare(
            expected,
            actual,
            checks,
            "hygienic-step-identities",
            |query, rows| {
                let id = &query.source;
                for step in &query.linked.steps {
                    if let StepIdentified::Assigned(identity) = step.name.1 {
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
impl<I: CheckServicePort + 'static> ReplayCase<RecordingKit, I> for RemapReplay {
    const OPERATION: OperationId = OperationId::new("ryoql.select-remap");
    type Prepared = Input<I>;
    type Expected = Vec<String>;
    type Output<'a> = Vec<Result<CheckedQuery, CheckError>>;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        check::invocation(capture, kit, "bound-call")
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        check::checked(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        <ArgumentsReplay as ReplayCase<RecordingKit, I>>::verify(expected, actual, checks);
    }
}
