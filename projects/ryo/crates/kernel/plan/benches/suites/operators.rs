//! Resolve an ordered projection with a source index other than zero.
use crate::builder;
use crate::fixtures::PackInput;
use crate::suites::expansion as packs;
use ryo_operators::OperatorCall;
use ryo_plan::expansion::interface::ExpansionServicePort;
use ryo_plan::expansion::service as expansion;
use ryo_plan::expansion::types::ExpandedPack;
use ryo_plan::lower::types::RuleEmit;
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError,
};

/// Resolve an ordered projection with a source index other than zero.
pub(crate) struct OperatorCallsReplay;

impl<X: ExpansionServicePort + 'static> ReplayCase<RecordingKit, X> for OperatorCallsReplay {
    const OPERATION: OperationId = OperationId::new("plan.expansion.operator-call");
    type Prepared = PackInput<X>;
    type Expected = Vec<String>;
    type Output<'a> = ExpandedPack;
    fn prepare(
        capture: &Capture,
        kit: X,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        packs::prepare_control(capture, "controls/project.ryoql", "PROJECT\t", kit)
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        packs::expand_pack(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let mut found = Vec::new();
        if let ([rule], []) = (actual.rules.as_slice(), actual.unplanned.as_slice())
            && let RuleEmit::Written(emit) = &rule.emit
            && let [
                OperatorCall::Base(_),
                OperatorCall::Select(_),
                OperatorCall::Project(project),
            ] = expansion::calls(&actual.steps)
        {
            let columns = project
                .columns
                .iter()
                .map(AsRef::as_ref)
                .collect::<Vec<_>>()
                .join(",");
            found.push(format!(
                "PROJECT\tfrom={}\tcolumns={columns}\temit={}",
                usize::from(project.from),
                usize::from(emit.step)
            ));
        }
        builder::matches_rows(checks, "ordered-projection", expected, &found);
    }
}
