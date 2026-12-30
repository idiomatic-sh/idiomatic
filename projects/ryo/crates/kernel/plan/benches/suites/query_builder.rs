//! Replay captured `QueryBuilderServicePort` and `BuilderServicePort` operations.

use instrumentation::Off;
use ryo_plan::compare_plan::concepts::compare_lowerer;
use ryo_plan::compare_plan::types::StageOneMatch;
use ryo_plan::pattern_lower;
use ryo_plan::pattern_plan::concepts::pattern_lowerer;
use ryo_plan::pattern_plan::types::CaptureMode;
use ryo_plan::query_builder::concepts::builder as builder_core;
use ryo_plan::query_builder::concepts::builder::interface::BuilderServicePort;
use ryo_plan::query_builder::errors::QueryBuildError;
use ryo_plan::query_builder::factory;
use ryo_plan::query_builder::interface::QueryBuilderServicePort;
use ryo_plan::query_builder::types::{
    CaptureBinding, EmitExtent, MatchQueryStage, MultiQuerySpec, NodeAnchor, QueryClause,
    QuerySpec, RuleArm, SuppressionPolicy,
};
use ryo_relations::description::types::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers, KindVocabulary,
    KindWord, LanguageName, MultiValuedFields, ProviderCapabilities, RawNameNormalization,
    StringDecodedSource, SyntaxPropertyMask,
};
use ryo_relations::table::types::Count;
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError,
};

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

fn prepare_builder_fixture(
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

fn single_node_spec(kind: &str) -> QuerySpec {
    let mut root = NodeAnchor::kind(kind);
    root.node_bind = CaptureBinding::Named("x".into());
    QuerySpec::of(RuleArm::Emit {
        clause: QueryClause::matching(root),
        primary: "x".into(),
        extent: EmitExtent::Primary,
        suppression: SuppressionPolicy::None,
    })
}

/// Replay covering every method of `QueryBuilderServicePort`.
pub(crate) struct QueryBuilderReplay;

impl ReplayCase<RecordingKit> for QueryBuilderReplay {
    const OPERATION: OperationId = OperationId::new("plan.query_builder");
    type Prepared = (String, KindVocabulary, RecordingKit);
    type Expected = usize;
    type Output<'a> = Result<usize, QueryBuildError>;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_builder_fixture(capture, kit)
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let pat = pattern_lower::factory::new(pattern_lowerer::factory::new(Off), Off);
        let cmp_pat = pattern_lower::factory::new(pattern_lowerer::factory::new(Off), Off);
        let cmp = compare_lowerer::factory::new(cmp_pat, Off);
        let core = builder_core::factory::new(pat, cmp, Off);
        let builder = factory::new(core, state.2.clone());
        let caps = replay_capabilities();
        let spec = single_node_spec(state.0.as_str());
        let mp =
            QueryBuilderServicePort::build_match(&builder, &spec, &state.1, Count(1_usize), caps)?;
        debug_assert_eq!(mp.first.root.capture, CaptureMode::Project);
        let multi = MultiQuerySpec {
            match_query: MatchQueryStage::Present(spec),
            ..MultiQuerySpec::empty()
        };
        let qp = QueryBuilderServicePort::build_query(
            &builder,
            &multi,
            &state.1,
            Count(1_usize),
            &[],
            caps,
        )?;
        match qp.match_plan {
            StageOneMatch::Present(plan) => Ok(1_usize + plan.alternatives.len()),
            StageOneMatch::Absent => Ok(0_usize),
        }
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "query_builder",
            if actual == Ok(*expected) {
                Ok(())
            } else {
                Err(ReplayError::new("unexpected query builder plan output"))
            },
        );
    }
}

/// Replay covering every method of `BuilderServicePort`.
pub(crate) struct BuilderCoreReplay;

impl ReplayCase<RecordingKit> for BuilderCoreReplay {
    const OPERATION: OperationId = OperationId::new("plan.query_builder.builder");
    type Prepared = (String, KindVocabulary, RecordingKit);
    type Expected = usize;
    type Output<'a> = Result<usize, QueryBuildError>;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_builder_fixture(capture, kit)
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let pat = pattern_lower::factory::new(pattern_lowerer::factory::new(Off), Off);
        let cmp_pat = pattern_lower::factory::new(pattern_lowerer::factory::new(Off), Off);
        let cmp = compare_lowerer::factory::new(cmp_pat, Off);
        let core = builder_core::factory::new(pat, cmp, state.2.clone());
        let caps = replay_capabilities();
        let spec = single_node_spec(state.0.as_str());
        let mp = BuilderServicePort::build_match(&core, &spec, &state.1, Count(1_usize), caps)?;
        debug_assert_eq!(mp.first.root.capture, CaptureMode::Project);
        let multi = MultiQuerySpec {
            match_query: MatchQueryStage::Present(spec),
            ..MultiQuerySpec::empty()
        };
        let qp =
            BuilderServicePort::build_query(&core, &multi, &state.1, Count(1_usize), &[], caps)?;
        match qp.match_plan {
            StageOneMatch::Present(plan) => Ok(1_usize + plan.alternatives.len()),
            StageOneMatch::Absent => Ok(0_usize),
        }
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "builder_core",
            if actual == Ok(*expected) {
                Ok(())
            } else {
                Err(ReplayError::new("unexpected builder core plan output"))
            },
        );
    }
}
