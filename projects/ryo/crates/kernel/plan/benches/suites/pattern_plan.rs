//! Replay the captured structural projection and pattern lowerer contracts.
use instrumentation::Off;
use ryo_plan::pattern_lower::types::{ConditionEnv, LoweredScalar, RuleDefs, ScalarDomain};
use ryo_plan::pattern_plan::{
    concepts::pattern_lowerer::{self, interface::PatternLowererServicePort},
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
use ryo_ryoql::pattern::interface::PatternServicePort;
use ryo_ryoql::pattern::types::{PatternLibrary, WrittenValue};
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;
use std::collections::BTreeMap;

/// Build default replay capabilities for the structural projection fixture.
fn replay_capabilities() -> ProviderCapabilities {
    ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL,
        token_properties: SyntaxPropertyMask::ALL,
        static_name_raw_bytes: RawNameNormalization::Normalized,
        string_decoded_source: StringDecodedSource::LocalSpan,
        multi_valued_fields: MultiValuedFields::EMPTY,
        escape_introducers: EscapeIntroducers::None,
        binding_target_source: BindingTargetSource::MayBeSynthetic,
        scoped_directives: DirectiveSupport::Unsupported,
        binding_root_axis: BindingRootSupport::Unsupported,
    }
}

/// Prepare shared structural projection fixture inputs.
fn prepare_projection(
    capture: &Capture,
    kit: RecordingKit,
) -> Result<Preparation<(String, KindVocabulary, RecordingKit), usize>, ReplayError> {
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
        prepare_projection(capture, kit)
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let tokens = ryo_ryoql::query_tokens::factory::new(Off);
        let parser = ryo_ryoql::factory::new(tokens, PatternLibrary::empty(), Off);
        let lowerer =
            ryo_plan::pattern_lower::factory::new(pattern_lowerer::factory::new(Off), Off);
        let planner = ryo_plan::factory::new(parser, lowerer, state.2.clone());
        let capabilities = replay_capabilities();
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

/// Verified outcome of exercising every `PatternLowererServicePort` method.
pub(crate) struct PatternLowererOutcome {
    /// Lowered plan from `lower_rule`.
    plan: MatchPlan,
    /// Clause count from `explain_plan`.
    profile_clauses: Count,
    /// Bound clause count from `bind_clause_set`.
    bound_clauses: usize,
    /// Lowered extraction scalar from `lower_extract_scalar`.
    scalar: LoweredScalar,
    /// Resolved slot index from `resolve_slot`.
    slot: Count,
}

/// Measured replay exercising every method of `PatternLowererServicePort`.
pub(crate) struct PatternLowererReplay;

impl ReplayCase<RecordingKit> for PatternLowererReplay {
    const OPERATION: OperationId = OperationId::new("plan.pattern_plan.pattern_lowerer");
    type Prepared = (String, KindVocabulary, RecordingKit);
    type Expected = usize;
    type Output<'a> = Result<PatternLowererOutcome, PatternFault>;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_projection(capture, kit)
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let tokens = ryo_ryoql::query_tokens::factory::new(Off);
        let parser = ryo_ryoql::factory::new(tokens, PatternLibrary::empty(), Off);
        let rule = PatternServicePort::parse(&parser, state.0.as_str().into())
            .map_err(PatternFault::Syntax)?;
        let lowerer = pattern_lowerer::factory::new(state.2.clone());
        let capabilities = replay_capabilities();
        let plan = PatternLowererServicePort::lower_rule(
            &lowerer,
            &rule,
            &state.1,
            1_usize.into(),
            capabilities,
        )?;
        let profile = PatternLowererServicePort::explain_plan(&lowerer, &plan);
        let defs = RuleDefs {
            patterns: rule.patterns.as_slice(),
            steps: rule.steps.as_slice(),
            consts: rule.consts.as_slice(),
        };
        let bound = PatternLowererServicePort::bind_clause_set(
            &lowerer,
            defs,
            &rule.first,
            &[],
            &state.1,
            1_usize.into(),
            capabilities.multi_valued_fields,
        )?;
        let first_bound = bound.0.first().ok_or(PatternFault::Element)?;
        PatternLowererServicePort::check_descendant_scans(
            &lowerer,
            &first_bound.matcher.root,
            &state.1,
            capabilities.multi_valued_fields,
        )?;
        let mut names = vec![WordText::from("x")];
        let aliases = BTreeMap::new();
        let mut env = ConditionEnv {
            names: &mut names,
            aliases: &aliases,
            consts: rule.consts.as_slice(),
            vocabulary: &state.1,
            node_count: 1_usize.into(),
        };
        let scalar = PatternLowererServicePort::lower_extract_scalar(
            &lowerer,
            &WrittenValue::Property(WordText::from("x"), WordText::from("text")),
            &mut env,
        )?;
        let slot =
            PatternLowererServicePort::resolve_slot(&lowerer, &WordText::from("x"), &mut env)?;
        Ok(PatternLowererOutcome {
            plan,
            profile_clauses: profile.clauses,
            bound_clauses: bound.0.len(),
            scalar,
            slot,
        })
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let correct = actual.is_ok_and(|outcome| {
            outcome.plan.first.root.capture == CaptureMode::Project
                && matches!(
                    outcome.plan.first.root.kinds.as_slice(),
                    [kind] if usize::from(u16::from(*kind)) == *expected
                )
                && outcome.profile_clauses == Count(1)
                && outcome.bound_clauses == 1
                && outcome.scalar.domain == ScalarDomain::Text
                && outcome.slot == Count(0)
        });
        checks.check(
            "lowerer",
            if correct {
                Ok(())
            } else {
                Err(ReplayError::new("unexpected pattern lowerer outcome"))
            },
        );
    }
}
