//! Original observation inputs phase observations reached through the public checker.
use super::check::{Input, restore};
use instrumentation::Instruments;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use std::marker::PhantomData;
/// Replay the authenticated reject shadowed observation source expectation.
pub(crate) struct ObservationInputsReplay<I>(PhantomData<I>);
impl<I: Instruments> ReplayCase<I> for ObservationInputsReplay<I> {
    const OPERATION: OperationId = OperationId::new("ryoql.observation_inputs");
    type Prepared = Input<I>;
    type Expected = (String, Vec<String>);
    type Output<'a> = Vec<Result<ryo_ryoql::CheckedQuery, ryo_ryoql::CheckError>>;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let mut data = restore(capture, kit, "observation_inputs")?;
        let mut request = data
            .prepared
            .requests
            .pop()
            .ok_or_else(|| ReplayError::new("missing control captured root"))?;
        let control_id = ryo_ryoql::syntax::service::root_id(&request.text).to_string();
        request.observations.push(ryo_ryoql::BoundObservationInput {
            name: "function".to_owned().into(),
            columns: Vec::new(),
            scope: ryo_operators::StepScope::PerFile,
        });
        data.prepared.requests = vec![request];
        Ok(Preparation {
            prepared: data.prepared,
            expected: (control_id, data.expected),
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        super::check::checked(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let (control_id, expected_rows) = expected;
        let rows = actual
            .into_iter()
            .map(|result| match result {
                Err(error) => format!("observation_inputs\t{control_id}\t{error}"),
                Ok(_) => String::from("unexpectedly accepted"),
            })
            .collect::<Vec<_>>();
        super::check::matches_rows(
            checks,
            "reject-shadowed-observation-source",
            expected_rows,
            &rows,
        );
    }
}
