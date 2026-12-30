//! Replay captured multi-stage query planning and verify independent answers.

use instrumentation::Off;
use ryo_plan::compare_plan::{
    concepts::compare_lowerer::{self, interface::CompareLowererServicePort},
    errors::ComparePlanError,
    factory,
    interface::ComparePlanServicePort,
    types::{
        CompareBindingPlan, CompareCellType, CompareClause, CompareColumnRef, CompareEmitAnchor,
        CompareExpr, ComparePredicate, ParameterBindings, QueryPlan, ScalarEquiDir, StageOneMatch,
    },
};
use ryo_plan::pattern_lower;
use ryo_plan::pattern_plan::concepts::pattern_lowerer;
use ryo_relations::description::types::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers, KindVocabulary,
    KindWord, LanguageName, MultiValuedFields, ProviderCapabilities, RawNameNormalization,
    StringDecodedSource, SyntaxPropertyMask,
};
use ryo_relations::table::types::Count;
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError,
};
use ryo_ryoql::pattern::interface::PatternServicePort as _;
use ryo_ryoql::pattern::types::PatternLibrary;
use ryo_ryoql::query_tokens::types::WordText;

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

fn prepare_compare_fixture(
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

fn sample_equi_columns() -> (CompareExpr, CompareExpr) {
    (
        CompareExpr::Column(CompareColumnRef {
            binding: Count::ZERO,
            column: Count::ZERO,
            cell_type: CompareCellType::Text,
        }),
        CompareExpr::Column(CompareColumnRef {
            binding: Count(1_usize),
            column: Count::ZERO,
            cell_type: CompareCellType::Text,
        }),
    )
}

/// One independently selected multi-stage planner service replay.
pub(crate) struct ComparePlanReplay;

impl ReplayCase<RecordingKit> for ComparePlanReplay {
    const OPERATION: OperationId = OperationId::new("plan.compare_plan");
    type Prepared = (String, KindVocabulary, RecordingKit);
    type Expected = usize;
    type Output<'a> = Result<QueryPlan, ComparePlanError>;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_compare_fixture(capture, kit)
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let tokens = ryo_ryoql::query_tokens::factory::new(Off);
        let parser = ryo_ryoql::factory::new(tokens, PatternLibrary::empty(), Off);
        let pat_lower = pattern_lower::factory::new(pattern_lowerer::factory::new(Off), Off);
        let lowerer = compare_lowerer::factory::new(pat_lower, Off);
        let planner = factory::new(parser, lowerer, state.2.clone());
        let capabilities = replay_capabilities();
        let bindings = ParameterBindings::empty();
        let validated = ComparePlanServicePort::validate_query_with_capabilities(
            &planner,
            state.0.as_str().into(),
            &state.1,
            1_usize.into(),
            &[],
            &[],
            capabilities,
        )?;
        debug_assert_eq!(
            usize::from(validated.match_clauses),
            1_usize,
            "expected one validated match clause"
        );
        let lowered = ComparePlanServicePort::lower_with_params_and_capabilities(
            &planner,
            state.0.as_str().into(),
            &state.1,
            1_usize.into(),
            &bindings,
            capabilities,
        )?;
        debug_assert!(
            lowered.alternatives.is_empty(),
            "expected single match clause without alternatives"
        );
        let (left_col, right_col) = sample_equi_columns();
        let dir = ComparePlanServicePort::classify_scalar_equi_pair(
            &planner,
            &left_col,
            &right_col,
            &[Count::ZERO],
            Count(1_usize),
        );
        debug_assert_eq!(dir, ScalarEquiDir::LeftProbeRightBuild);
        let regex =
            ComparePlanServicePort::glob_to_regex_source(&planner, &WordText::from("src/*.txt"));
        debug_assert_eq!(regex.as_ref(), "^src/[^/]*\\.txt$");
        ComparePlanServicePort::plan_query_with_capabilities(
            &planner,
            state.0.as_str().into(),
            &state.1,
            1_usize.into(),
            &[],
            &bindings,
            capabilities,
        )
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let correct = actual.is_ok_and(|plan| match plan.match_plan {
            StageOneMatch::Present(mp) => 1_usize + mp.alternatives.len() == *expected,
            StageOneMatch::Absent => *expected == 0_usize,
        });
        checks.check(
            "compare_plan",
            if correct {
                Ok(())
            } else {
                Err(ReplayError::new("unexpected multi-stage query plan"))
            },
        );
    }
}

/// One independently selected `CompareLowererServicePort` sub-concept replay.
pub(crate) struct CompareLowererReplay;

impl ReplayCase<RecordingKit> for CompareLowererReplay {
    const OPERATION: OperationId = OperationId::new("plan.compare_plan.compare_lowerer");
    type Prepared = (String, KindVocabulary, RecordingKit);
    type Expected = usize;
    type Output<'a> = Result<QueryPlan, ComparePlanError>;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_compare_fixture(capture, kit)
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let tokens = ryo_ryoql::query_tokens::factory::new(Off);
        let parser = ryo_ryoql::factory::new(tokens, PatternLibrary::empty(), Off);
        let pat_lower = pattern_lower::factory::new(pattern_lowerer::factory::new(Off), Off);
        let lowerer = compare_lowerer::factory::new(pat_lower, state.2.clone());
        let capabilities = replay_capabilities();
        let bindings = ParameterBindings::empty();
        let parsed_validate = parser.parse_program(state.0.as_str().into())?;
        let validated = CompareLowererServicePort::validate_program(
            &lowerer,
            parsed_validate,
            &state.1,
            1_usize.into(),
            &[],
            &[],
            capabilities,
        )?;
        debug_assert_eq!(
            usize::from(validated.match_clauses),
            1_usize,
            "expected one validated match clause"
        );
        let parsed_match = parser.parse_program(state.0.as_str().into())?;
        let lowered = CompareLowererServicePort::lower_match_only(
            &lowerer,
            parsed_match,
            &state.1,
            1_usize.into(),
            &bindings,
            capabilities,
        )?;
        CompareLowererServicePort::admit_match_clause(&lowerer, &lowered.first, capabilities)?;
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
            fields: Vec::new(),
        };
        CompareLowererServicePort::admit_compare_clause(&lowerer, &sample_compare)?;
        debug_assert!(
            lowered.alternatives.is_empty(),
            "expected single match clause without alternatives"
        );
        let (left_col, right_col) = sample_equi_columns();
        let dir = CompareLowererServicePort::classify_scalar_equi_pair(
            &lowerer,
            &left_col,
            &right_col,
            &[Count::ZERO],
            Count(1_usize),
        );
        debug_assert_eq!(dir, ScalarEquiDir::LeftProbeRightBuild);
        let regex =
            CompareLowererServicePort::glob_to_regex_source(&lowerer, &WordText::from("src/*.txt"));
        debug_assert_eq!(regex.as_ref(), "^src/[^/]*\\.txt$");
        let parsed_plan = parser.parse_program(state.0.as_str().into())?;
        CompareLowererServicePort::plan_program(
            &lowerer,
            parsed_plan,
            &state.1,
            1_usize.into(),
            &[],
            &bindings,
            capabilities,
        )
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let correct = actual.is_ok_and(|plan| match plan.match_plan {
            StageOneMatch::Present(mp) => 1_usize + mp.alternatives.len() == *expected,
            StageOneMatch::Absent => *expected == 0_usize,
        });
        checks.check(
            "compare_lowerer",
            if correct {
                Ok(())
            } else {
                Err(ReplayError::new("unexpected compare lowerer query plan"))
            },
        );
    }
}
