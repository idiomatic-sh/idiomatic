//! Replay captured `PatternPlanServicePort` and `PatternLowererServicePort` operations.

use instrumentation::Off;
use ryo_plan::compare_plan::concepts::compare_lowerer;
use ryo_plan::pattern_lower;
use ryo_plan::pattern_plan::{
    concepts::pattern_lowerer::{factory as lowerer_factory, interface::PatternLowererServicePort},
    interface::PatternPlanServicePort,
    types::{
        CaptureMode, EmissionPolicy, LineSpatialFilter, MatchClause, MatchElement, MatchExtent,
        PatternFault, SlotNames, StructuralMatch, StructuralTest,
    },
};
use ryo_plan::query_builder;
use ryo_plan::query_builder::concepts::builder as builder_core;
use ryo_plan::query_builder::errors::QueryBuildError;
use ryo_plan::query_builder::schema::{
    AutoAnchor, CaptureBinding, EmitExtent, QueryClause, QuerySpec, RuleArm,
};
use ryo_plan::query_builder::types::SuppressionPolicy;
use ryo_relations::description::types::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers, KindBits,
    KindVocabulary, KindWord, LanguageName, MultiValuedFields, ProviderCapabilities,
    RawNameNormalization, StringDecodedSource, SyntaxPropertyMask, WordText,
};
use ryo_relations::table::types::Count;
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError,
};

/// Default capabilities used across structural plan replay cases.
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

/// Load the captured kind vocabulary and expected clause count.
fn prepare_plan_fixture(
    capture: &Capture,
    kit: RecordingKit,
) -> Result<Preparation<(String, KindVocabulary, RecordingKit), usize>, ReplayError> {
    let kind = str::from_utf8(capture.file("kind.txt")?)
        .map_err(|error| ReplayError::new(error.to_string()))?
        .trim()
        .to_owned();
    let oracle = str::from_utf8(capture.file("expected.txt")?)
        .map_err(|error| ReplayError::new(error.to_string()))?
        .trim();
    Ok(Preparation {
        prepared: (
            kind.clone(),
            KindVocabulary {
                grammar: Vec::new(),
                roots: Vec::new(),
                language: LanguageName::from(String::from("unit")),
                kinds: vec![KindWord::from(kind)],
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

/// Replay covering every method of `PatternPlanServicePort`.
pub(crate) struct PatternPlanReplay;

impl ReplayCase<RecordingKit> for PatternPlanReplay {
    const OPERATION: OperationId = OperationId::new("plan.pattern_plan");
    type Prepared = (String, KindVocabulary, RecordingKit);
    type Expected = usize;
    type Output<'a> = Result<usize, QueryBuildError>;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_plan_fixture(capture, kit)
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let pat = pattern_lower::factory::new(lowerer_factory::new(Off), Off);
        let cmp = compare_lowerer::factory::new(Off);
        let core = builder_core::factory::new(pat, cmp, Off);
        let qb = query_builder::factory::new(core, Off);
        let planner = ryo_plan::factory::new(qb, state.2.clone());
        let mut root = AutoAnchor::kind(state.0.as_str());
        root.auto_bind = CaptureBinding::Named("x".into());
        let spec = QuerySpec::of(RuleArm::Emit {
            clause: QueryClause::matching(root),
            primary: "x".into(),
            extent: EmitExtent::Primary,
            suppression: SuppressionPolicy::None,
        });
        let plan = PatternPlanServicePort::lower_with_capabilities(
            &planner,
            &spec,
            &state.1,
            Count(1_usize),
            replay_capabilities(),
        )?;
        Ok(1_usize + plan.alternatives.len())
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "projection",
            if actual == Ok(*expected) {
                Ok(())
            } else {
                Err(ReplayError::new("unexpected structural projection"))
            },
        );
    }
}

/// Replay covering every method of `PatternLowererServicePort`.
pub(crate) struct PatternLowererReplay;

impl ReplayCase<RecordingKit> for PatternLowererReplay {
    const OPERATION: OperationId = OperationId::new("plan.pattern_plan.pattern_lowerer");
    type Prepared = (String, KindVocabulary, RecordingKit);
    type Expected = usize;
    type Output<'a> = Result<usize, PatternFault>;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_plan_fixture(capture, kit)
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let lowerer = lowerer_factory::new(state.2.clone());
        let clause = MatchClause {
            root: StructuralMatch {
                element: MatchElement::Node,
                kinds: vec![KindBits::from(0_u16)],
                line_spatial: LineSpatialFilter::Any,
                tests: vec![StructuralTest::Source(WordText::from("abc"))],
                edges: Vec::new(),
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: Vec::new(),
            or_groups: Vec::new(),
            suppression: EmissionPolicy::Unconditional,
        };
        let finalized = PatternLowererServicePort::finalize_clause(
            &lowerer,
            clause.clone(),
            SlotNames(vec![WordText::from("x")]),
            &state.1,
            Count(1_usize),
            MultiValuedFields::EMPTY,
        )?;
        let pinned_finalized = PatternLowererServicePort::finalize_clause_with_pinned(
            &lowerer,
            clause,
            SlotNames(vec![WordText::from("x")]),
            &state.1,
            Count(1_usize),
            MultiValuedFields::EMPTY,
            &[],
        )?;
        PatternLowererServicePort::check_descendant_scans(
            &lowerer,
            &pinned_finalized.root,
            &state.1,
            MultiValuedFields::EMPTY,
        )?;
        Ok(usize::from(finalized.root.capture == CaptureMode::Project))
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "lowerer",
            if actual == Ok(*expected) {
                Ok(())
            } else {
                Err(ReplayError::new("unexpected pattern lowerer output"))
            },
        );
    }
}
