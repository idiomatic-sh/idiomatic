//! Replay captured `QueryBuilderServicePort`, `BuilderServicePort`, and `CompareLowererServicePort` operations.

use instrumentation::Off;
use ryo_plan::compare_plan::{
    concepts::compare_lowerer::{
        self, interface::CompareLowererServicePort, types::PatternValidationCache,
    },
    errors::ComparePlanError,
    types::{
        CompareBindingPlan, CompareCellType, CompareClause, CompareColumnRef, CompareEmitAnchor,
        CompareEmitWitness, CompareExpr, ComparePredicate, ScalarEquiDir, StageOneMatch,
    },
};
use ryo_plan::pattern_lower;
use ryo_plan::pattern_plan::concepts::pattern_lowerer;
use ryo_plan::pattern_plan::types::{
    CaptureMode, EmissionPolicy, LineSpatialFilter, MatchClause, MatchElement, MatchExtent,
    StructuralMatch, StructuralTest,
};
use ryo_plan::query_builder::concepts::builder as builder_core;
use ryo_plan::query_builder::concepts::builder::interface::BuilderServicePort;
use ryo_plan::query_builder::errors::QueryBuildError;
use ryo_plan::query_builder::factory;
use ryo_plan::query_builder::interface::QueryBuilderServicePort;
use ryo_plan::query_builder::schema::{
    AutoAnchor, CaptureBinding, EmitExtent, MatchQueryStage, MultiQuerySpec, QueryClause,
    QuerySpec, RuleArm,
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

/// Default capabilities used across query builder replay cases.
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

/// Construct a minimal single-node `QuerySpec` projecting `x`.
fn single_node_spec(kind: &str) -> QuerySpec {
    let mut root = AutoAnchor::kind(kind);
    root.auto_bind = CaptureBinding::Named("x".into());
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
        let cmp = compare_lowerer::factory::new(Off);
        let core = builder_core::factory::new(pat, cmp, Off);
        let builder = factory::new(core, state.2.clone());
        let caps = replay_capabilities();
        let spec = single_node_spec(state.0.as_str());
        let mp =
            QueryBuilderServicePort::build_match(&builder, &spec, &state.1, Count(1_usize), caps)?;
        debug_assert_eq!(
            mp.first.root.capture,
            CaptureMode::Project,
            "expected projected root capture"
        );
        let mp_pack = QueryBuilderServicePort::build_match_pack(
            &builder,
            std::slice::from_ref(&spec),
            &state.1,
            Count(1_usize),
            caps,
        )
        .map_err(|pack_err| pack_err.error)?
        .0;
        debug_assert_eq!(mp_pack.len(), 1_usize, "expected one plan in match pack");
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
        let qp_pack = QueryBuilderServicePort::build_query_pack(
            &builder,
            &[multi],
            &state.1,
            Count(1_usize),
            &[],
            caps,
        )
        .map_err(|pack_err| pack_err.error)?
        .0;
        debug_assert_eq!(qp_pack.len(), 1_usize, "expected one plan in query pack");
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
        let cmp = compare_lowerer::factory::new(Off);
        let core = builder_core::factory::new(pat, cmp, state.2.clone());
        let caps = replay_capabilities();
        let spec = single_node_spec(state.0.as_str());
        let mp = BuilderServicePort::build_match(&core, &spec, &state.1, Count(1_usize), caps)?;
        debug_assert_eq!(
            mp.first.root.capture,
            CaptureMode::Project,
            "expected projected root capture"
        );
        let mp_pack = BuilderServicePort::build_match_pack(
            &core,
            std::slice::from_ref(&spec),
            &state.1,
            Count(1_usize),
            caps,
        )
        .map_err(|pack_err| pack_err.error)?
        .0;
        debug_assert_eq!(
            mp_pack.len(),
            1_usize,
            "expected one plan in core match pack"
        );
        let multi = MultiQuerySpec {
            match_query: MatchQueryStage::Present(spec),
            ..MultiQuerySpec::empty()
        };
        let qp =
            BuilderServicePort::build_query(&core, &multi, &state.1, Count(1_usize), &[], caps)?;
        let qp_pack = BuilderServicePort::build_query_pack(
            &core,
            &[multi],
            &state.1,
            Count(1_usize),
            &[],
            caps,
        )
        .map_err(|pack_err| pack_err.error)?
        .0;
        debug_assert_eq!(
            qp_pack.len(),
            1_usize,
            "expected one plan in core query pack"
        );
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

/// Replay covering every method of `CompareLowererServicePort`.
pub(crate) struct CompareLowererReplay;

impl ReplayCase<RecordingKit> for CompareLowererReplay {
    const OPERATION: OperationId = OperationId::new("plan.compare_plan.compare_lowerer");
    type Prepared = (String, KindVocabulary, RecordingKit);
    type Expected = usize;
    type Output<'a> = Result<usize, ComparePlanError>;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_builder_fixture(capture, kit)
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let lowerer = compare_lowerer::factory::new(state.2.clone());
        let caps = replay_capabilities();
        let sample_match = MatchClause {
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
        CompareLowererServicePort::admit_match_clause(&lowerer, &sample_match, caps)?;
        let mut cache = PatternValidationCache::empty();
        CompareLowererServicePort::admit_match_clause_cached(
            &lowerer,
            &sample_match,
            caps,
            &mut cache,
        )?;
        let sample_compare = CompareClause {
            bindings: vec![CompareBindingPlan {
                alias: WordText::from("a"),
                relation: WordText::from("files"),
            }],
            predicate: ComparePredicate::True,
            anchor: CompareEmitAnchor::FileColumn(CompareColumnRef {
                binding: Count::ZERO,
                column: Count::ZERO,
                cell_type: CompareCellType::File,
            }),
            witness: CompareEmitWitness::Absent,
            fields: Vec::new(),
        };
        CompareLowererServicePort::admit_compare_clause(&lowerer, &sample_compare)?;
        CompareLowererServicePort::admit_compare_clause_cached(
            &lowerer,
            &sample_compare,
            &mut cache,
        )?;
        let left_col = CompareExpr::Column(CompareColumnRef {
            binding: Count::ZERO,
            column: Count::ZERO,
            cell_type: CompareCellType::Text,
        });
        let right_col = CompareExpr::Column(CompareColumnRef {
            binding: Count(1_usize),
            column: Count::ZERO,
            cell_type: CompareCellType::Text,
        });
        let dir = CompareLowererServicePort::classify_scalar_equi_pair(
            &lowerer,
            &left_col,
            &right_col,
            &[Count::ZERO],
            Count(1_usize),
        );
        debug_assert_eq!(
            dir,
            ScalarEquiDir::LeftProbeRightBuild,
            "expected left-probe right-build equi key"
        );
        let regex =
            CompareLowererServicePort::glob_to_regex_source(&lowerer, &WordText::from("src/*.txt"));
        debug_assert_eq!(
            regex.as_ref(),
            "^src/[^/]*\\.txt$",
            "expected anchored glob regex"
        );
        Ok(1_usize)
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "compare_lowerer",
            if actual == Ok(*expected) {
                Ok(())
            } else {
                Err(ReplayError::new("unexpected compare lowerer result"))
            },
        );
    }
}
