//! Classify the captured cross-file emit step with the worker's selected catalog.
use crate::{corpus, programs};
use ryo_engine::completeness::types::CompletenessInputs;
use ryo_engine::selection::interface::SelectionServicePort as _;
use ryo_operators::completeness::interface::CompletenessServicePort;
use ryo_operators::completeness::types::AbsenceSensitivity;
use ryo_operators::{
    OperatorCall, OperatorCatalog as _, OperatorCatalogService, OperatorItems, OperatorName,
};
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError,
};

/// Measure just the classification of the captured positive join.
pub(crate) struct CompletenessReplay;

impl CompletenessReplay {
    /// Select the actual production recorder and catalog before preparing the plan.
    pub(crate) fn bind(kit: &RecordingKit) -> impl CompletenessServicePort + use<> {
        let instruments = kit.at_point("engine.completeness.sensitivity_of");
        ryo_engine::factory::new(CompletenessInputs {
            operators: OperatorCatalogService::new(OperatorItems::all(), instruments.clone()),
            instruments,
        })
        .completeness()
    }
}

impl<P> ReplayCase<RecordingKit, P> for CompletenessReplay
where
    P: CompletenessServicePort + 'static,
{
    const OPERATION: OperationId = OperationId::new("engine.completeness.sensitivity_of");
    type Prepared = (P, OperatorCall);
    type Expected = bool;
    type Output<'a>
        = AbsenceSensitivity
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: P,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        corpus::check_ops(capture, <Self as ReplayCase<RecordingKit, P>>::OPERATION, 1)?;
        let fixture = corpus::decode_capture(capture)?;
        let programs = programs::build_engine_programs(&fixture.present_word);
        let call = super::cross_file::closed_emit(&programs)?;
        if kit.operators().name(call) != OperatorName::Select {
            return Err(ReplayError::new(
                "expected a two-source select in the closed rule",
            ));
        }
        // The captured rule joins positive evidence only, so missing inputs cannot remove answers.
        Ok(Preparation {
            prepared: (kit, call.clone()),
            expected: true,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state.0.sensitivity_of(&state.1)
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "completeness-positive-join",
            ((*expected) == (actual == AbsenceSensitivity::Monotonic))
                .then_some(())
                .ok_or_else(|| {
                    ReplayError::new(format!(
                        "expected monotonic={expected}, observed {actual:?}"
                    ))
                }),
        );
    }
}
