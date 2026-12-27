//! Replay the captured structural projection and verify the independent answer.
use instrumentation::Off;
use ryo_plan::pattern_plan::{
    interface::PatternPlanServicePort,
    types::{CaptureMode, MatchPlan, PatternFault},
};
use ryo_relations::description::types::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers, KindVocabulary,
    KindWord, LanguageName, MultiValuedFields, ProviderCapabilities, RawNameNormalization,
    StringDecodedSource, SyntaxPropertyMask,
};
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError,
};
use ryo_ryoql::pattern::types::PatternLibrary;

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
            .trim()
            .to_owned();
        let oracle = str::from_utf8(capture.file("expected.txt")?)
            .map_err(|error| ReplayError::new(error.to_string()))?
            .trim();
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
        let tokens = ryo_ryoql::query_tokens::factory::new(Off);
        let parser = ryo_ryoql::factory::new(tokens, PatternLibrary::empty(), Off);
        let planner = ryo_plan::factory::new(parser, state.2.clone());
        let capabilities = ProviderCapabilities {
            supported_properties: SyntaxPropertyMask::ALL,
            token_properties: SyntaxPropertyMask::ALL,
            static_name_raw_bytes: RawNameNormalization::Normalized,
            string_decoded_source: StringDecodedSource::LocalSpan,
            multi_valued_fields: MultiValuedFields::EMPTY,
            escape_introducers: EscapeIntroducers::None,
            binding_target_source: BindingTargetSource::MayBeSynthetic,
            scoped_directives: DirectiveSupport::Unsupported,
            binding_root_axis: BindingRootSupport::Unsupported,
        };
        let plan = PatternPlanServicePort::lower_with_capabilities(
            &planner,
            state.0.as_str().into(),
            &state.1,
            1_usize.into(),
            capabilities,
        )?;
        let profile = PatternPlanServicePort::explain(&planner, &plan);
        debug_assert_eq!(
            usize::from(profile.clauses),
            1,
            "expected one compiled clause"
        );
        Ok(plan)
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let correct = actual.is_ok_and(|plan| {
            plan.first.root.capture == CaptureMode::Project
                && matches!(
                    plan.first.root.kinds.as_slice(),
                    [kind] if usize::from(u16::from(*kind)) == *expected
                )
        });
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
