//! Replay complete statement typing.
use ryo_plan::typing::interface::TypingServicePort;
use ryo_plan::typing::types::LocatedFault;
use ryo_plan::typing::types::TypedQuery;
use ryo_replay::Capture;
use ryo_replay::OperationId;
use ryo_replay::OracleChecks;
use ryo_replay::Preparation;
use ryo_replay::RecordingKit;
use ryo_replay::ReplayCase;
use ryo_replay::ReplayError;
use ryo_ryoql::check::interface::CheckServicePort as _;

use super::typing;
use super::typing::TypedControl;
/// Measure one statement pass from source selection through projection and emit.
pub(crate) struct StatementTypesReplay;

impl<L: TypingServicePort + 'static> ReplayCase<RecordingKit, L> for StatementTypesReplay {
    const OPERATION: OperationId = OperationId::new("plan.typing.statements");
    type Prepared = TypedControl<L>;
    type Output<'a> = Result<TypedQuery, Box<LocatedFault>>;
    type Expected = Vec<String>;
    fn prepare(
        capture: &Capture,
        kit: L,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        typing::prepare_typed(capture, "controls/project.ryoql", "TYPED-PROJECT\t", kit)
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state.service.check(&state.query)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        typing::verify_typed(
            "statement-program",
            "TYPED-PROJECT",
            expected,
            &actual,
            checks,
        );
    }
}
