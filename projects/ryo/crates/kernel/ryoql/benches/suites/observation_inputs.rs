//! Original observation inputs phase observations reached through the public checker.
use super::check::{Input, restore};
use instrumentation::Instruments;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_ryoql::{
    BoundObservationInput, ObservationInputs as _, ObservationInputsError,
    ObservationInputsService, QueryRequest,
};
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
        request.observations.push(BoundObservationInput {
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

/// Local input and the original caller declarations, ready for one admission.
pub(crate) struct ColumnsInput {
    /// Local admission with the replay recorder.
    admission: ObservationInputsService<ryo_replay::RecordingKit>,
    /// Request containing the hosted and named sources.
    request: QueryRequest,
    /// Observation with the captured duplicate column.
    input: BoundObservationInput,
}

/// Verify the local duplicate column refusal after the catalog admits a fresh name.
pub(crate) struct ColumnsReplay;
impl ReplayCase<ryo_replay::RecordingKit> for ColumnsReplay {
    const OPERATION: OperationId = OperationId::new("ryoql.input-columns");
    type Prepared = ColumnsInput;
    type Expected = Vec<String>;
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
        let column = ryo_ryoql::ObservationColumn {
            name: "id".to_owned().into(),
            kind: ryo_table::CellKind::Node,
        };
        let input = BoundObservationInput {
            name: "observed".to_owned().into(),
            columns: vec![column.clone(), column],
            scope: ryo_operators::StepScope::PerFile,
        };
        if !request.observations.is_empty() {
            return Err(ReplayError::new(
                "the duplicate-column control must be the first binding",
            ));
        }
        Ok(Preparation {
            prepared: ColumnsInput {
                admission: ObservationInputsService::new(kit),
                request,
                input,
            },
            expected: data.expected,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state.admission.validate_local_input(
            &mut std::collections::BTreeSet::new(),
            &state.request.named,
            &state.request.hosted,
            &state.input,
        )
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let row = match actual {
            Err(error @ ObservationInputsError::Column { .. }) => {
                let refusal = ryo_ryoql::CheckError::ObservationInputs {
                    message: error.to_string().into(),
                };
                format!("input-columns\t{refusal}")
            }
            Err(error) => format!("unexpected refusal: {error}"),
            Ok(()) => String::from("unexpected acceptance"),
        };
        super::check::matches_rows(checks, "duplicate-column", expected, &[row]);
    }
}
