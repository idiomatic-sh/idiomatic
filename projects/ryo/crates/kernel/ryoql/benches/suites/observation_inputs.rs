//! Original observation inputs phase observations reached through the public checker.
use super::check::{Input, restore};
use instrumentation::Instruments;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_ryoql::{ObservationInputs as _, ObservationInputsError, ObservationInputsService};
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
        let control_id = ryo_ryoql::ryo_ql_syntax::service::root_id(&request.text).to_string();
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

/// Verify the local duplicate column refusal after the catalog admits a fresh name.
pub(crate) struct ColumnsReplay;
impl ReplayCase<ryo_replay::RecordingKit> for ColumnsReplay {
    const OPERATION: OperationId = OperationId::new("ryoql.input-columns");
    type Prepared = Input<ryo_replay::ComponentKit>;
    type Expected = Vec<String>;
    type Output<'a> = Vec<Result<ryo_ryoql::CheckedQuery, ryo_ryoql::CheckError>>;
    fn prepare(
        capture: &Capture,
        kit: ryo_replay::RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let mut data = restore(
            capture,
            kit.at_point("ryo_ryoql::observation_inputs::service::validate_local_input"),
            "input-columns",
        )?;
        let mut request = data
            .prepared
            .requests
            .pop()
            .ok_or_else(|| ReplayError::new("missing control root"))?;
        request.observations.push(duplicate_column());
        data.prepared.requests = vec![request];
        Ok(data)
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        super::check::checked(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let rows = actual
            .into_iter()
            .map(|result| match result {
                Err(error @ ryo_ryoql::CheckError::ObservationInputs { .. }) => {
                    format!("input-columns\t{error}")
                }
                Err(error) => format!("unexpected refusal: {error}"),
                Ok(_) => String::from("unexpected acceptance"),
            })
            .collect::<Vec<_>>();
        super::check::matches_rows(checks, "duplicate-column", expected, &rows);
    }
}

/// Bind the same duplicate column for the checker and direct admission cases.
fn duplicate_column() -> ryo_ryoql::BoundObservationInput {
    let column = ryo_ryoql::ObservationColumn {
        name: "id".to_owned().into(),
        kind: ryo_table::table::types::CellKind::Node,
    };
    ryo_ryoql::BoundObservationInput {
        name: "observed".to_owned().into(),
        columns: vec![column.clone(), column],
        scope: ryo_operators::StepScope::PerFile,
    }
}

/// Measure the local admission policy before the checker projects its diagnostic.
pub(crate) struct LocalReplay;
impl ReplayCase<ryo_replay::RecordingKit> for LocalReplay {
    const OPERATION: OperationId = OperationId::new("ryoql.local-input");
    type Prepared = (
        ObservationInputsService<ryo_replay::RecordingKit>,
        ryo_ryoql::QueryRequest,
        ryo_ryoql::BoundObservationInput,
    );
    type Expected = String;
    type Output<'a> = Result<(), ObservationInputsError>;
    fn prepare(
        capture: &Capture,
        kit: ryo_replay::RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let mut data = restore(capture, instrumentation::Off, "input-columns")?;
        let request = data
            .prepared
            .requests
            .pop()
            .ok_or_else(|| ReplayError::new("missing control root"))?;
        if !request.observations.is_empty() {
            return Err(ReplayError::new("expected an initial observation binding"));
        }
        let [refusal] = data.expected.as_slice() else {
            return Err(ReplayError::new("expected one duplicate column refusal"));
        };
        let expected = refusal
            .strip_prefix("input-columns\tinvalid observation inputs: ")
            .ok_or_else(|| ReplayError::new("invalid archived duplicate column refusal"))?;
        Ok(Preparation {
            prepared: (
                ObservationInputsService::new(kit),
                request,
                duplicate_column(),
            ),
            expected: expected.to_owned(),
        })
    }
    fn run((admission, request, input): &mut Self::Prepared) -> Self::Output<'_> {
        admission.validate_local_input(
            &mut std::collections::BTreeSet::new(),
            &request.named,
            &request.hosted,
            input,
        )
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "local-column-refusal",
            match actual {
                Err(error @ ObservationInputsError::Column { .. })
                    if error.to_string() == *expected =>
                {
                    Ok(())
                }
                other => Err(ReplayError::new(format!(
                    "expected {expected:?}, observed {other:?}"
                ))),
            },
        );
    }
}
