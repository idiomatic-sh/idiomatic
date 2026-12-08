//! Original validation phase observations reached through the public checker.
use super::check::{Input, restore};
use instrumentation::Instruments;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use std::marker::PhantomData;
/// Replay the authenticated reject unregistered source expectation.
pub(crate) struct ValidationReplay<I>(PhantomData<I>);
impl<I: Instruments> ReplayCase<I> for ValidationReplay<I> {
    const OPERATION: OperationId = OperationId::new("ryoql.validation");
    type Prepared = Input<I>;
    type Expected = (String, Vec<String>);
    type Output<'a> = Vec<Result<ryo_ryoql::CheckedQuery, ryo_ryoql::CheckError>>;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let mut data = restore(capture, kit, "validation")?;
        let mutations = crate::fixtures::mutations(capture)?;
        let mut request = data
            .prepared
            .requests
            .pop()
            .ok_or_else(|| ReplayError::new("missing control captured root"))?;
        let control_id = ryo_ryoql::syntax::service::root_id(&request.text).to_string();
        let original = <&str>::from(ryo_ryoql::syntax::service::root(&request.text));
        let replaced = original.replace(
            &mutations.validation_relation,
            "unregistered-capture-source",
        );
        if replaced == original {
            return Err(ReplayError::new("original control source has changed"));
        }
        request.text = ryo_ryoql::syntax::service::with_modules(
            control_id.as_str().into(),
            replaced.as_str().into(),
            ryo_ryoql::syntax::service::modules(&request.text),
        )
        .map_err(|error| ReplayError::new(error.to_string()))?;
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
                Err(error) => format!("validation\t{control_id}\t{error}"),
                Ok(_) => String::from("unexpectedly accepted"),
            })
            .collect::<Vec<_>>();
        super::check::matches_rows(checks, "reject-unregistered-source", expected_rows, &rows);
    }
}
