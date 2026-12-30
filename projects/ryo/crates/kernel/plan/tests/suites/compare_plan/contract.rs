//! Check captured multi-stage query planning contracts.

use instrumentation::Off;
use ryo_plan::compare_plan::{
    concepts::compare_lowerer,
    factory,
    interface::ComparePlanServicePort as _,
    types::{
        CompareCellType, CompareColumnRef, CompareExpr, ParameterBindings, ScalarEquiDir,
        StageOneMatch,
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
use ryo_ryoql::pattern::types::PatternLibrary;
use ryo_ryoql::query_tokens::types::WordText;

#[test]
fn multi_stage_query_planning_contract() {
    let vocabulary = KindVocabulary {
        grammar: Vec::new(),
        roots: Vec::new(),
        language: LanguageName::from(String::from("unit")),
        kinds: vec![KindWord::from(String::from("root"))],
        fields: Vec::new(),
        fixed: Vec::new(),
    };
    let tokens = ryo_ryoql::query_tokens::factory::new(Off);
    let parser = ryo_ryoql::factory::new(tokens, PatternLibrary::empty(), Off);
    let pat_lower = pattern_lower::factory::new(pattern_lowerer::factory::new(Off), Off);
    let lowerer = compare_lowerer::factory::new(pat_lower, Off);
    let planner = factory::new(parser, lowerer, Off);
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
    let query = "match x: root where x.source = abc; emit x;";
    let bindings = ParameterBindings::empty();
    let validated = planner
        .validate_query_with_capabilities(
            query.into(),
            &vocabulary,
            1_usize.into(),
            &[],
            &[],
            capabilities,
        )
        .expect("validated");
    assert_eq!(validated.match_clauses, 1_usize.into());

    let lowered = planner
        .lower_with_params_and_capabilities(
            query.into(),
            &vocabulary,
            1_usize.into(),
            &bindings,
            capabilities,
        )
        .expect("lowered");
    assert!(lowered.alternatives.is_empty());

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
    assert_eq!(
        planner.classify_scalar_equi_pair(&left_col, &right_col, &[Count::ZERO], Count(1_usize)),
        ScalarEquiDir::LeftProbeRightBuild
    );
    assert_eq!(
        planner
            .glob_to_regex_source(&WordText::from("src/*.txt"))
            .as_ref(),
        "^src/[^/]*\\.txt$"
    );

    let planned = planner
        .plan_query_with_capabilities(
            query.into(),
            &vocabulary,
            1_usize.into(),
            &[],
            &bindings,
            capabilities,
        )
        .expect("planned");
    assert!(matches!(planned.match_plan, StageOneMatch::Present(_)));
}
