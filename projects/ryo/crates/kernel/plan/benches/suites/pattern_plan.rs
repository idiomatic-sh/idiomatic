//! Replay the captured structural projection and verify the independent answer.
use instrumentation::Off;
use ryo_plan::pattern_plan::{
    interface::PatternPlanServicePort,
    types::{CaptureMode, MatchPlan, PatternFault},
};
use ryo_relations::description::types::{KindVocabulary, KindWord, LanguageName};
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError,
};
/// One independently selected service replay.
pub(crate) struct PatternPlanReplay;
impl ReplayCase<RecordingKit> for PatternPlanReplay {
    const OPERATION: OperationId = OperationId::new("plan.pattern_plan");
    type Prepared = (String, KindVocabulary, RecordingKit);
    type Expected = usize;
    type Output<'a> = Result<MatchPlan, PatternFault>;
    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let source = str::from_utf8(capture.file("rule.txt")?)
            .map_err(|error| ReplayError::new(error.to_string()))?
            .to_owned();
        let oracle = str::from_utf8(capture.file("expected.txt")?)
            .map_err(|error| ReplayError::new(error.to_string()))?;
        Ok(Preparation {
            prepared: (
                source,
                KindVocabulary {
                    grammar: Vec::new(),
                    roots: Vec::new(),
                    language: LanguageName::from(String::from("unit")),
                    kinds: vec![KindWord::from(String::from("root"))],
                    fields: Vec::new(),
                    fixed: Vec::new(),
                },
                kit,
            ),
            expected: oracle
                .parse::<usize>()
                .map_err(|error| ReplayError::new(error.to_string()))?,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let service = crate::graph::patterns(state.2.clone(), Off);
        let plan = PatternPlanServicePort::lower(
            &service,
            state.0.as_str().into(),
            &state.1,
            1_usize.into(),
        )?;
        let _profile = PatternPlanServicePort::explain(&service, &plan);
        Ok(plan)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let correct=actual.is_ok_and(|plan|plan.first.root.capture==CaptureMode::Project && matches!(plan.first.root.kinds.as_slice(),[kind] if usize::from(u16::from(*kind))==*expected));
        checks.check(
            "projection",
            if correct {
                Ok(())
            } else {
                Err(ReplayError::new("unexpected structural projection"))
            },
        );
    }
}
