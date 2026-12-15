//! Resolve span, text and tree transformations.
use crate::builder;
use crate::fixtures::PackInput;
use crate::suites::expansion as packs;
use ryo_operators::OperatorCall;
use ryo_plan::expansion::interface::ExpansionServicePort;
use ryo_plan::expansion::service as expansion;
use ryo_plan::expansion::types::ExpandedPack;
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError,
};

/// Resolve span, text and tree transformations.
pub(crate) struct TextCallsReplay;

impl<X: ExpansionServicePort + 'static> ReplayCase<RecordingKit, X> for TextCallsReplay {
    const OPERATION: OperationId = OperationId::new("plan.expansion.text-call");
    type Prepared = PackInput<X>;
    type Expected = Vec<String>;
    type Output<'a> = ExpandedPack;
    fn prepare(
        capture: &Capture,
        kit: X,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        packs::prepare_control(capture, "controls/bounds.ryoql", "BOUNDS\t", kit)
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        packs::expand_pack(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let mut found = Vec::new();
        if let ([_], []) = (actual.rules.as_slice(), actual.unplanned.as_slice())
            && let [
                OperatorCall::Base(_),
                OperatorCall::Select(_),
                OperatorCall::SpanBounds(bounds),
            ] = expansion::calls(&actual.steps)
        {
            found.push(format!(
                "BOUNDS\tfrom={}\tspan={}\tstart={}\tend={}",
                usize::from(bounds.from),
                bounds.span.as_ref(),
                bounds.start_output.as_ref(),
                bounds.end_output.as_ref()
            ));
        }
        builder::matches_rows(checks, "span-outputs", expected, &found);
    }
}
