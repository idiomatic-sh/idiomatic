//! Classify the captured cross-file emit step by its operator identity.
use crate::{corpus, programs};
use ryo_engine::completeness::types::CompletenessInputs;
use ryo_engine::selection::interface::SelectionServicePort as _;
use ryo_operators::completeness::interface::CompletenessServicePort;
use ryo_operators::completeness::types::AbsenceSensitivity;
use ryo_operators::operator_catalog::interface::OperatorCatalogServicePort as OperatorCatalog;
use ryo_operators::OperatorCatalogService;
use ryo_operators::OperatorItems;
use ryo_operators::operator_catalog::types::OperatorName;
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError,
};

/// Measure just the classification of the captured positive join.
pub(crate) struct CompletenessReplay;

impl CompletenessReplay {
    /// Bind the worker catalog and record only classification at the selected point.
    pub(crate) fn bind(
        kit: &RecordingKit,
    ) -> (
        impl CompletenessServicePort + use<>,
        impl OperatorCatalog + use<>,
    ) {
        let instruments = kit.at_point("engine.completeness.sensitivity_of");
        let policy = ryo_engine::factory::new(CompletenessInputs { instruments }).completeness();
        let operators = OperatorCatalogService::new(OperatorItems::all(), kit.clone());
        (policy, operators)
    }
}

impl<P, O> ReplayCase<RecordingKit, (P, O)> for CompletenessReplay
where
    P: CompletenessServicePort + 'static,
    O: OperatorCatalog + 'static,
{
    const OPERATION: OperationId = OperationId::new("engine.completeness.sensitivity_of");
    type Prepared = (P, OperatorName);
    type Expected = bool;
    type Output<'a>
        = AbsenceSensitivity
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        (policy, operators): (P, O),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        corpus::check_ops(
            capture,
            <Self as ReplayCase<RecordingKit, (P, O)>>::OPERATION,
            1,
        )?;
        let fixture = corpus::decode_capture(capture)?;
        let programs = programs::build_engine_programs(&fixture.present_word);
        let name = super::cross_file::closed_emit(&programs, &operators)?;
        // The captured rule joins positive evidence only, so missing inputs cannot remove answers.
        Ok(Preparation {
            prepared: (policy, name),
            expected: true,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state.0.sensitivity_of(state.1)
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
